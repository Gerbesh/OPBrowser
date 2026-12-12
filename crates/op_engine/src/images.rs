//! Bounded DOM and CSS-generated image subresources on the navigation worker.

mod inline_svg;

use op_css::{ComputedStyleMap, Display, GeneratedContentItem, PseudoElement};
use op_dom::{Document, ElementData, NodeId};
use op_image::RasterImage;
use op_layout::{GeneratedImageResources, ImageResources};
use op_net::{NetworkContext, resolve_image_source};
use std::collections::HashMap;
use std::sync::Arc;
use std::time::{Duration, Instant};

const MAX_IMAGE_NODES: usize = 32;
const MAX_MASK_REFERENCES: usize = 512;
const MAX_REQUESTS: usize = 8;
const ENCODED_BUDGET: usize = 8 * 1024 * 1024;
const PIXEL_BUDGET: usize = 32 * 1024 * 1024;

#[derive(Debug, Default)]
pub(super) struct PageImages {
    pub elements: ImageResources,
    pub generated: GeneratedImageResources,
    pub backgrounds: ImageResources,
}

pub(super) fn load(
    network: &NetworkContext,
    document: &Document,
    base: &str,
    computed: &ComputedStyleMap,
    stylesheet_addresses: &HashMap<NodeId, String>,
) -> PageImages {
    load_resources(
        network,
        document,
        Some(base),
        computed,
        stylesheet_addresses,
    )
}

/// In-memory documents have no origin to resolve external subresources.
pub(super) fn load_embedded(
    network: &NetworkContext,
    document: &Document,
    computed: &ComputedStyleMap,
) -> PageImages {
    load_resources(network, document, None, computed, &HashMap::new())
}

fn load_resources(
    network: &NetworkContext,
    document: &Document,
    page_base: Option<&str>,
    computed: &ComputedStyleMap,
    stylesheet_addresses: &HashMap<NodeId, String>,
) -> PageImages {
    let mut loader = Loader {
        network,
        page_base,
        started: Instant::now(),
        cache: HashMap::new(),
        requests: 0,
        encoded: 0,
        pixels: 0,
    };
    let mut images = PageImages::default();
    let candidates = collect_candidates(
        document,
        page_base.unwrap_or_default(),
        computed,
        stylesheet_addresses,
    );
    for candidate in candidates {
        let Some(image) = loader.fetch(candidate.base, candidate.source) else {
            continue;
        };
        match candidate.target {
            Target::Element(id, _) => images.elements.insert(id, image),
            Target::Background(id) => images.backgrounds.insert(id, image),
            Target::Generated(id, pseudo, index) => {
                images.generated.insert((id, pseudo, index), image)
            }
            Target::Mask(id, pseudo) => images.generated.masks.insert((id, pseudo), image),
        };
    }
    inline_svg::load(
        document,
        computed,
        &mut images.elements,
        PIXEL_BUDGET - loader.pixels,
    );
    images
}

#[derive(Clone, Copy, PartialEq, Eq, PartialOrd, Ord)]
enum FetchPriority {
    High,
    Auto,
    Low,
}

fn fetch_priority(element: &ElementData) -> FetchPriority {
    match element
        .attributes
        .iter()
        .find(|attr| attr.name == "fetchpriority")
    {
        Some(attr) if attr.value.eq_ignore_ascii_case("high") => FetchPriority::High,
        Some(attr) if attr.value.eq_ignore_ascii_case("low") => FetchPriority::Low,
        _ => FetchPriority::Auto,
    }
}

enum Target {
    Element(NodeId, FetchPriority),
    Background(NodeId),
    Generated(NodeId, PseudoElement, usize),
    Mask(NodeId, PseudoElement),
}

struct Candidate<'a> {
    target: Target,
    base: &'a str,
    source: &'a str,
}

fn collect_candidates<'a>(
    document: &'a Document,
    base: &'a str,
    computed: &'a ComputedStyleMap,
    stylesheet_addresses: &'a HashMap<NodeId, String>,
) -> Vec<Candidate<'a>> {
    // Apply reference limits in tree order, before priority can reorder requests.
    // Repeated masks share the same request, transfer and pixel budgets as images.
    let mut images_left = MAX_IMAGE_NODES;
    let mut masks_left = MAX_MASK_REFERENCES;
    let mut candidates = Vec::new();
    let mut enqueue = |target, base: &'a str, source: &'a str| {
        let remaining = match target {
            Target::Mask(..) => &mut masks_left,
            _ => &mut images_left,
        };
        if *remaining > 0 {
            *remaining -= 1;
            candidates.push(Candidate {
                target,
                base,
                source,
            });
        }
    };
    let mut search = vec![document.root()];
    let mut root = document.root();
    while let Some(id) = search.pop() {
        if document
            .element(id)
            .is_some_and(|element| element.tag_name == "body")
        {
            root = id;
            break;
        }
        search.extend(document.children(id).iter().rev());
    }
    let mut stack = vec![(root, false)];
    while let Some((id, after)) = stack.pop() {
        if computed
            .style_for(id)
            .is_some_and(|style| style.display == Display::None)
        {
            continue;
        }
        if let Some(element) = document.element(id) {
            if matches!(
                element.tag_name.as_str(),
                "head" | "title" | "style" | "script" | "meta" | "link" | "template"
            ) {
                continue;
            }
            let pseudo = if after {
                PseudoElement::After
            } else {
                PseudoElement::Before
            };
            if let Some(generated) = computed.pseudo_style_for(id, pseudo)
                && generated.style.display != Display::None
            {
                if generated.is_mask_icon()
                    && let Some((url, style_node)) = &generated.mask_image
                {
                    let resource_base = stylesheet_addresses
                        .get(style_node)
                        .map_or(base, String::as_str);
                    enqueue(Target::Mask(id, pseudo), resource_base, url);
                }
                for (index, item) in generated.items.iter().enumerate() {
                    if let GeneratedContentItem::Image { url, style_node } = item {
                        let resource_base = stylesheet_addresses
                            .get(style_node)
                            .map_or(base, String::as_str);
                        enqueue(Target::Generated(id, pseudo, index), resource_base, url);
                    }
                }
            }
            if after {
                continue;
            }
            if let Some((url, source_node)) = computed.background_image_for(id) {
                let resource_base = stylesheet_addresses
                    .get(&source_node)
                    .map_or(base, String::as_str);
                enqueue(Target::Background(id), resource_base, url);
            }
            if element.tag_name == "img" {
                if let Some(src) = element
                    .attributes
                    .iter()
                    .find(|attribute| attribute.name == "src")
                {
                    enqueue(
                        Target::Element(id, fetch_priority(element)),
                        base,
                        &src.value,
                    );
                }
                continue;
            }
            stack.push((id, true));
        } else if after {
            continue;
        }
        stack.extend(
            document
                .children(id)
                .iter()
                .rev()
                .map(|child| (*child, false)),
        );
    }
    // Stable ordering retains the original DOM/CSS traversal within each class.
    candidates.sort_by_key(|candidate| match candidate.target {
        Target::Element(_, priority) => priority,
        _ => FetchPriority::Auto,
    });
    candidates
}

struct Loader<'a> {
    network: &'a NetworkContext,
    page_base: Option<&'a str>,
    started: Instant,
    cache: HashMap<String, Option<Arc<RasterImage>>>,
    requests: usize,
    encoded: usize,
    pixels: usize,
}

impl Loader<'_> {
    fn fetch(&mut self, base: &str, source: &str) -> Option<Arc<RasterImage>> {
        if self.page_base.is_none()
            && !source
                .get(..5)
                .is_some_and(|s| s.eq_ignore_ascii_case("data:"))
        {
            return None;
        }
        let source = resolve_image_source(Some(base), source).ok()?;
        if let Some(image) = self.cache.get(&source) {
            return image.clone();
        }
        if self.requests >= MAX_REQUESTS
            || self.encoded >= ENCODED_BUDGET
            || self.pixels >= PIXEL_BUDGET
            || self.started.elapsed() > Duration::from_secs(10)
        {
            return None;
        }
        self.requests += 1;
        let image = self
            .network
            .load_image_for_page(&source, self.page_base, ENCODED_BUDGET - self.encoded)
            .ok()
            .and_then(|bytes| {
                self.encoded += bytes.len();
                op_image::decode(&bytes, PIXEL_BUDGET - self.pixels).ok()
            })
            .map(|image| {
                self.pixels += image.pixels().len();
                Arc::new(image)
            });
        self.cache.insert(source, image.clone());
        image
    }
}
