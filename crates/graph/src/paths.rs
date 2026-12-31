//! Every path of a model with what it stands at (`docs/architecture.md`, section 3): what a rename of a function or of a
//! type goes through, in each file of a project (commands.md 6.7, `function.rename`, `type.rename`). It walks the model
//! as [`File::renumber`] does, and says nothing of what a path means: the caller judges that.
//!
//! It recurses on the model, as `Clone` and `Eq` do: the nesting limit bounds it.

use labcraft_types::Name;

use crate::{
    Arg, Arm, Body, Branching, Call, Carry, Clause, ClauseKind, Constant, Decl, FieldInit, File, For, ForIn, Loop, Operand, OrderRef, Path, Pattern,
    Rhs, Signature, Statement, StatementKind, StructLit, TypeExpr, Yield,
};

/// Where a path stands.
#[derive(Clone, Copy, Debug, PartialEq, Eq, Hash)]
pub enum PathAt {
    /// A `use` line: a library.
    Use,
    /// A type written in a signature, a carry, a type argument, a field of a struct type, or the bound of a generic.
    Type,
    /// What a call calls: a function, or a variant that holds values (`Reading.Value(v)`).
    Callee,
    /// An operand: a value and its fields (`step.low`), a function passed as a value, or a variant (`Verdict.Pass`).
    Operand,
    /// The type of a struct construction (`Step { … }`).
    Struct,
    /// The variant of a pattern (`State.Init`, `Reading.Value(v)`).
    Variant,
    /// The category of a pattern of `handle` (`io.timeout`).
    Category,
    /// The source of an arm of `events` (`voltage`, `quit`): an element or a value, never a function or a type (R-23).
    Source,
}

impl File {
    /// Calls `each` on every path of the file but those of its `layout` and `icon` sections, which name no function and
    /// no type. Those of the `default:` argument of the `panel` section (`default: Mode.Fast`) are included: a type names
    /// them. `default` is the name of that argument in the file, if the file has it; the other arguments (`mode: held`)
    /// name a mode or a bare word, never a function or a type, so they are not walked.
    pub fn paths_mut(&mut self, default: Option<Name>, each: &mut dyn FnMut(PathAt, &mut Path)) {
        self.names_mut(default, each, &mut |_| {});
    }

    /// [`File::paths_mut`], and `bracket` on every [`Operand::Bracket`]: `[f]` can be an array of one function (R-5), which no path
    /// writes.
    pub fn names_mut(&mut self, default: Option<Name>, each: &mut dyn FnMut(PathAt, &mut Path), bracket: &mut dyn FnMut(&mut Operand)) {
        let mut walk = Walk { path: each, field: &mut |_| {}, bracket };
        self.walk(&mut walk);
        self.walk_panel(&mut walk, &|name| default.is_some() && name == default);
    }

    /// Calls `path` on every path that can name a member of a type (spec 3.2), a field or a variant, those of
    /// [`File::paths_mut`] and those of every argument of the `panel` section, and `field` on every field that a
    /// construction gives (`Step { low: 1 V }`).
    pub fn members_mut(&mut self, path: &mut dyn FnMut(PathAt, &mut Path), field: &mut dyn FnMut(&mut FieldInit)) {
        let mut walk = Walk { path, field, bracket: &mut |_| {} };
        self.walk(&mut walk);
        self.walk_panel(&mut walk, &|_| true);
    }

    /// The arguments of the panel whose name `keep` takes.
    fn walk_panel(&mut self, walk: &mut Walk<'_>, keep: &dyn Fn(Option<Name>) -> bool) {
        for item in self.panel.iter_mut().flat_map(|panel| &mut panel.items) {
            for arg in item.args.as_deref_mut().unwrap_or_default() {
                match arg {
                    Arg::Value { name, value, .. } if keep(*name) => walk.operand(value),
                    Arg::Value { .. } => {}
                    Arg::After { refs, .. } if keep(None) => {
                        for order in refs {
                            if let OrderRef::Value(operand) = order {
                                walk.operand(operand);
                            }
                        }
                    }
                    Arg::After { .. } => {}
                }
            }
        }
    }

    fn walk(&mut self, walk: &mut Walk<'_>) {
        for line in &mut self.uses {
            (walk.path)(PathAt::Use, &mut line.path);
        }
        match &mut self.decl {
            Decl::Function(function) => {
                walk.signature(&mut function.signature);
                walk.body(&mut function.body);
            }
            Decl::Extern(function) => {
                walk.args(&mut function.args);
                walk.signature(&mut function.signature);
            }
            Decl::Type(decl) => {
                for generic in &mut decl.generics {
                    if let Some(bound) = &mut generic.bound {
                        (walk.path)(PathAt::Type, bound);
                    }
                }
                walk.type_expr(&mut decl.ty);
            }
        }
    }
}

struct Walk<'a> {
    path: &'a mut dyn FnMut(PathAt, &mut Path),
    field: &'a mut dyn FnMut(&mut FieldInit),
    bracket: &'a mut dyn FnMut(&mut Operand),
}

impl Walk<'_> {
    fn signature(&mut self, signature: &mut Signature) {
        for generic in &mut signature.generics {
            if let Some(bound) = &mut generic.bound {
                (self.path)(PathAt::Type, bound);
            }
        }
        for param in &mut signature.params {
            self.type_expr(&mut param.ty);
            match &mut param.default {
                Some(Constant::Operand(operand)) => self.operand(operand),
                Some(Constant::Call(call)) => self.call(call),
                Some(Constant::Struct(literal)) => self.struct_literal(literal),
                None => {}
            }
        }
        for output in &mut signature.outputs {
            self.type_expr(&mut output.ty);
        }
    }

    fn type_expr(&mut self, ty: &mut TypeExpr) {
        match ty {
            TypeExpr::Named(named) => {
                (self.path)(PathAt::Type, &mut named.path);
                for arg in &mut named.args {
                    self.type_expr(arg);
                }
            }
            TypeExpr::Array(array) => self.type_expr(&mut array.element),
            TypeExpr::Struct(structure) => {
                for field in &mut structure.fields {
                    self.type_expr(&mut field.ty);
                }
            }
            TypeExpr::Enum(enumeration) => {
                for variant in &mut enumeration.variants {
                    for payload in &mut variant.payload {
                        self.type_expr(payload);
                    }
                }
            }
            TypeExpr::Fn(function) => {
                for param in &mut function.params {
                    self.type_expr(&mut param.ty);
                }
                for output in &mut function.outputs {
                    self.type_expr(output);
                }
            }
        }
    }

    fn operand(&mut self, operand: &mut Operand) {
        match operand {
            Operand::Path(path) => (self.path)(PathAt::Operand, path),
            Operand::Array(_, values) => {
                for value in values {
                    self.operand(value);
                }
            }
            Operand::Bracket(..) => (self.bracket)(operand),
            Operand::Number(..) | Operand::Text(..) | Operand::Bool(..) | Operand::None(_) | Operand::Hole(_) => {}
        }
    }

    fn args(&mut self, args: &mut [Arg]) {
        for arg in args {
            match arg {
                Arg::Value { value, .. } => self.operand(value),
                Arg::After { refs, .. } => {
                    for order in refs {
                        if let OrderRef::Value(operand) = order {
                            self.operand(operand);
                        }
                    }
                }
            }
        }
    }

    fn body(&mut self, body: &mut Body) {
        for statement in &mut body.statements {
            self.statement(statement);
        }
    }

    fn statement(&mut self, statement: &mut Statement) {
        match &mut statement.kind {
            StatementKind::Binding { value, .. } => self.rhs(value),
            StatementKind::Call(call) => self.call(call),
            StatementKind::Gather(_, operand) | StatementKind::Until(operand) => self.operand(operand),
        }
    }

    fn rhs(&mut self, rhs: &mut Rhs) {
        match rhs {
            Rhs::Call(call) => self.call(call),
            Rhs::Match(branching) | Rhs::Handle(branching) => self.branching(branching),
            Rhs::Events(events) => {
                for arm in &mut events.arms {
                    self.arm(arm);
                }
            }
            Rhs::For(structure) => {
                let For { clauses, body, .. } = &mut **structure;
                self.clauses(clauses);
                self.body(body);
            }
            Rhs::Loop(structure) => {
                let Loop { clauses, body, .. } = &mut **structure;
                self.clauses(clauses);
                self.body(body);
            }
            Rhs::Struct(literal) => self.struct_literal(literal),
            Rhs::Operand(operand) => self.operand(operand),
        }
    }

    fn struct_literal(&mut self, literal: &mut StructLit) {
        let StructLit { path, fields, .. } = literal;
        (self.path)(PathAt::Struct, path);
        for field in fields {
            (self.field)(field);
            self.operand(&mut field.value);
        }
    }

    fn call(&mut self, call: &mut Call) {
        (self.path)(PathAt::Callee, &mut call.callee);
        for ty in &mut call.type_args {
            self.type_expr(ty);
        }
        self.args(&mut call.args);
    }

    fn branching(&mut self, branching: &mut Branching) {
        self.operand(&mut branching.selector);
        for arm in &mut branching.arms {
            self.arm(arm);
        }
    }

    fn arm(&mut self, arm: &mut Arm) {
        self.pattern(&mut arm.pattern);
        for pattern in &mut arm.others {
            self.pattern(pattern);
        }
        self.body(&mut arm.body);
        let Yield { values, .. } = &mut arm.yields;
        for value in values {
            self.operand(value);
        }
    }

    fn pattern(&mut self, pattern: &mut Pattern) {
        match pattern {
            Pattern::Literal(operand) => self.operand(operand),
            Pattern::Variant { path, .. } => (self.path)(PathAt::Variant, path),
            Pattern::Category { path, .. } => (self.path)(PathAt::Category, path),
            Pattern::Source { source, .. } => (self.path)(PathAt::Source, source),
            Pattern::Timeout { duration, .. } => self.operand(duration),
            Pattern::Range { .. } | Pattern::Ok { .. } | Pattern::Wildcard { .. } | Pattern::Code { .. } => {}
        }
    }

    fn clauses(&mut self, clauses: &mut [Clause]) {
        for Clause { kind, .. } in clauses {
            match kind {
                ClauseKind::In(ForIn { source, end, .. }) => {
                    self.operand(source);
                    if let Some(end) = end {
                        self.operand(end);
                    }
                }
                ClauseKind::Carry(Carry { ty, value, .. }) => {
                    if let Some(ty) = ty {
                        self.type_expr(ty);
                    }
                    self.operand(value);
                }
            }
        }
    }
}
