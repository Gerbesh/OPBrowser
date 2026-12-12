use super::*;
use crate::parser::classes::{ClassDefinition, MemberKind};

pub(super) fn is_super(expression: &Expression) -> bool {
    matches!(expression,Expression::Identifier(name) if matches!(name.as_str(),"\0super-static"|"\0super-instance"|"\0super-object"))
}

#[derive(Debug, Clone, PartialEq)]
pub(crate) struct ClassTemplate {
    pub name: Option<String>,
    pub derived: bool,
    pub members: Vec<MemberTemplate>,
}

#[derive(Debug, Clone, PartialEq)]
pub(crate) struct MemberTemplate {
    pub name: String,
    pub private: bool,
    pub is_static: bool,
    pub computed: bool,
    pub kind: MemberKind,
    pub function: Arc<FunctionTemplate>,
}

impl Compiler {
    pub(super) fn class_expression(&mut self, definition: &ClassDefinition) {
        if let Some(parent) = &definition.parent {
            self.expression(parent);
        }
        let members = definition
            .members
            .iter()
            .map(|member| {
                if let Some(key) = &member.computed {
                    self.expression(key);
                }
                let mut function = compile_function_template(
                    Some(member.name.clone()),
                    &member.params,
                    &member.body,
                    false,
                    member.is_async,
                    member.is_generator,
                );
                Arc::make_mut(&mut function).is_method = true;
                MemberTemplate {
                    name: member.name.clone(),
                    private: member.private,
                    is_static: member.is_static,
                    computed: member.computed.is_some(),
                    kind: member.kind,
                    function,
                }
            })
            .collect();
        self.code
            .push(Instruction::CreateClass(Arc::new(ClassTemplate {
                name: definition.name.clone(),
                derived: definition.parent.is_some(),
                members,
            })));
    }
}
