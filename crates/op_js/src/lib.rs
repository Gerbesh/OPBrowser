//! Original ECMAScript lexer, parser, bytecode compiler and interpreter.
//!
//! This crate intentionally owns the JavaScript implementation. It does not embed a
//! third-party ECMAScript engine.

mod await_lowering;
mod bytecode;
mod date;
mod error;
mod json;
mod lexer;
mod parser;
mod runtime;
mod value;

pub use error::{JsError, JsErrorKind};
pub use lexer::{Token, TokenKind, tokenize};
pub use parser::modules::{CompiledModule, compile_module, parse_module};
pub use parser::{
    ArrayBinding, AssignmentTarget, BinaryOp, CatchClause, ChainStep, Expression, ForInitializer,
    ImportPhase, LogicalOp, ObjectBinding, ObjectProperty, ObjectPropertyKind, Program, Statement,
    SwitchCase, TemplateStrings, UnaryOp, UpdateOp, VariableDeclarator, VariableKind, parse_script,
};
pub use runtime::modules::{ModuleId, ModuleRequest};
pub use runtime::{
    CanvasFrame, DomClickDispatch, DomElementSnapshot, DomOperation, DomTextMutation,
    JsGcPauseHistogram, JsGcPhaseTimings, JsGcReport, JsGcTelemetry, JsHeapReachability,
    JsHeapUsage, JsRuntime, NativeKeyboardInput, TextResponse,
};
pub use value::{JsSymbol, JsValue, ObjectId};

pub use bytecode::{CompiledScript, compile_script};
