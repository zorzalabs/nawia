//! Works out types that the program doesn't write down.
//!
//! In `var xs = []` nothing says yet what the array holds. So its type is
//! `Array<?1>`, where `?1` is an *unknown*: a box that is still empty. With
//! `xs.push(1)` later on, the checker has to make `?1` and `Int` the same type,
//! so it puts `Int` into the box, and from then on `xs` is an `Array<Int>`.
//!
//! Making two types the same is called *unification*. It walks through both
//! types at once. Where one of them has an empty box, the box gets what the
//! other one has. Where both have something, it must be the same on both sides,
//! or there is a mistake in the program.

use nawia_diagnostics::Span;

use crate::{Type, UnknownId};

/// How many parts a type may have when all its unknowns are filled in. Boxes in
/// boxes can describe types that are bigger than any memory:
/// `Result<?1, ?1>` where `?1` is `Result<?2, ?2>`, and so on. Types in real
/// programs have a handful of parts.
const MAX_SIZE: usize = 500;

/// What an unknown stands for, so that we can ask for it in the right words.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub(crate) enum Origin {
    /// The items of `[]`.
    Items,
    /// The keys or the values of `[:]`.
    Entries,
    /// The value in a `None`.
    Value,
    /// The error type of an `Ok`.
    ErrorOfOk,
    /// The value type of an `Err`.
    ValueOfErr,
    /// The result of `panic` as a value. It can stand for a function with any
    /// result. If nothing decides which one, it is `Never`, and nobody is asked.
    Nothing,
    /// Something else.
    Other,
}

#[derive(Debug, Clone)]
struct Unknown {
    origin: Origin,
    /// The code that made it.
    span: Span,
    /// The type, and the code that decided it.
    known: Option<(Type, Span)>,
}

/// Why two types can't be made the same.
#[derive(Debug, Clone, PartialEq)]
pub(crate) enum Clash {
    /// They are different. If an unknown was filled with one of them earlier,
    /// this is the code that did it.
    Different(Option<Span>),
    /// One would have to contain itself, or it would get much too big.
    Endless,
}

#[derive(Debug, Clone, Default)]
pub(crate) struct Unknowns {
    list: Vec<Unknown>,
}

impl Unknowns {
    /// A new unknown.
    pub fn fresh(&mut self, origin: Origin, span: Span) -> Type {
        self.list.push(Unknown {
            origin,
            span,
            known: None,
        });
        Type::Unknown(UnknownId(self.list.len() - 1))
    }

    /// What an unknown that is still open stands for.
    pub fn origin(&self, id: UnknownId) -> (Origin, Span) {
        (self.list[id.0].origin, self.list[id.0].span)
    }

    /// Follows filled unknowns until there is a real type or an open unknown.
    /// The parts of the type are left as they are.
    pub fn look(&self, ty: &Type) -> Type {
        self.look_for_reason(ty).0
    }

    fn look_for_reason(&self, ty: &Type) -> (Type, Option<Span>) {
        let mut ty = ty;
        let mut decided = None;
        while let Type::Unknown(id) = ty
            && let Some((known, span)) = &self.list[id.0].known
        {
            ty = known;
            decided = Some(*span);
        }
        (ty.clone(), decided)
    }

    /// Fills in all unknowns, as far as they are known. A type that gets too
    /// big becomes `Error`.
    pub fn fill(&self, ty: &Type) -> Type {
        let mut left = MAX_SIZE;
        self.fill_some(ty, &mut left).unwrap_or(Type::Error)
    }

    fn fill_some(&self, ty: &Type, left: &mut usize) -> Option<Type> {
        *left = left.checked_sub(1)?;
        let mut part = |ty: &Type| self.fill_some(ty, left).map(Box::new);
        Some(match self.look(ty) {
            Type::Array(item) => Type::Array(part(&item)?),
            Type::Option(value) => Type::Option(part(&value)?),
            Type::Result(value, error) => Type::Result(part(&value)?, part(&error)?),
            Type::Map(key, value) => Type::Map(part(&key)?, part(&value)?),
            Type::MapEntry(key, value) => Type::MapEntry(part(&key)?, part(&value)?),
            Type::Function(params, result) => {
                let params: Option<Vec<Type>> =
                    params.iter().map(|param| Some(*part(param)?)).collect();
                Type::Function(params?, part(&result)?)
            }
            Type::Unknown(id) if self.list[id.0].origin == Origin::Nothing => Type::Never,
            other => other,
        })
    }

    /// Makes two types the same. `at` is the code that needs it.
    pub fn unify(&mut self, a: &Type, b: &Type, at: Span) -> Result<(), Clash> {
        self.unify_some(a, b, at, &mut { MAX_SIZE })
    }

    fn unify_some(&mut self, a: &Type, b: &Type, at: Span, left: &mut usize) -> Result<(), Clash> {
        *left = left.checked_sub(1).ok_or(Clash::Endless)?;
        let (a, decided_a) = self.look_for_reason(a);
        let (b, decided_b) = self.look_for_reason(b);
        match (&a, &b) {
            (Type::Unknown(a), Type::Unknown(b)) if a == b => Ok(()),
            // The older one stays open. It is closer to the cause.
            (&Type::Unknown(x), &Type::Unknown(y)) => {
                let (old, new) = (x.0.min(y.0), x.0.max(y.0));
                self.list[new].known = Some((Type::Unknown(UnknownId(old)), at));
                Ok(())
            }
            // No value arrives, so this says nothing about the type.
            (Type::Never, _) | (_, Type::Never) => Ok(()),
            (&Type::Unknown(id), other) | (other, &Type::Unknown(id)) => {
                let mut left = MAX_SIZE;
                if self.mentions(other, id, &mut left).unwrap_or(true) {
                    return Err(Clash::Endless);
                }
                self.list[id.0].known = Some((other.clone(), at));
                Ok(())
            }
            (Type::Error, other) | (other, Type::Error) => {
                // Nothing is known about the parts, and nobody should ask.
                for part in other.parts() {
                    self.unify_some(part, &Type::Error, at, left)?;
                }
                Ok(())
            }
            (Type::Array(a), Type::Array(b)) | (Type::Option(a), Type::Option(b)) => {
                self.unify_some(a, b, at, left)
            }
            (Type::Result(value_a, error_a), Type::Result(value_b, error_b))
            | (Type::Map(value_a, error_a), Type::Map(value_b, error_b))
            | (Type::MapEntry(value_a, error_a), Type::MapEntry(value_b, error_b)) => {
                self.unify_some(value_a, value_b, at, left)?;
                self.unify_some(error_a, error_b, at, left)
            }
            (Type::Function(params_a, result_a), Type::Function(params_b, result_b))
                if params_a.len() == params_b.len() =>
            {
                for (a, b) in params_a.iter().zip(params_b) {
                    self.unify_some(a, b, at, left)?;
                }
                self.unify_some(result_a, result_b, at, left)
            }
            _ if a == b => Ok(()),
            _ => Err(Clash::Different(decided_b.or(decided_a))),
        }
    }

    /// Whether two types could turn out to be the same. Changes nothing.
    pub fn could_be(&self, a: &Type, b: &Type) -> bool {
        self.could_be_some(a, b, &mut { MAX_SIZE })
    }

    fn could_be_some(&self, a: &Type, b: &Type, left: &mut usize) -> bool {
        let Some(less) = left.checked_sub(1) else {
            return false;
        };
        *left = less;
        match (self.look(a), self.look(b)) {
            (Type::Unknown(_) | Type::Error | Type::Never, _)
            | (_, Type::Unknown(_) | Type::Error | Type::Never) => true,
            (a, b) => {
                let (parts_a, parts_b) = (a.parts(), b.parts());
                std::mem::discriminant(&a) == std::mem::discriminant(&b)
                    && parts_a.len() == parts_b.len()
                    && (!parts_a.is_empty() || a == b)
                    && (parts_a.iter().zip(&parts_b)).all(|(a, b)| self.could_be_some(a, b, left))
            }
        }
    }

    /// Whether `ty` contains the unknown `id`. `None` if it is too big to tell.
    fn mentions(&self, ty: &Type, id: UnknownId, left: &mut usize) -> Option<bool> {
        *left = left.checked_sub(1)?;
        let ty = self.look(ty);
        if ty == Type::Unknown(id) {
            return Some(true);
        }
        for part in ty.parts() {
            if self.mentions(part, id, left)? {
                return Some(true);
            }
        }
        Some(false)
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    fn array(item: Type) -> Type {
        Type::Array(Box::new(item))
    }

    #[test]
    fn an_unknown_gets_the_type_of_the_other_side() {
        let mut unknowns = Unknowns::default();
        let item = unknowns.fresh(Origin::Items, Span::at(0));
        let result = unknowns.unify(&array(item.clone()), &array(Type::Int), Span::at(5));
        assert_eq!(result, Ok(()));
        assert_eq!(unknowns.fill(&array(item.clone())), array(Type::Int));

        let clash = unknowns.unify(&Type::String, &item, Span::at(9));
        assert_eq!(clash, Err(Clash::Different(Some(Span::at(5)))));
    }

    #[test]
    fn two_unknowns_become_one() {
        let mut unknowns = Unknowns::default();
        let a = unknowns.fresh(Origin::Items, Span::at(0));
        let b = unknowns.fresh(Origin::Value, Span::at(1));
        assert_eq!(unknowns.unify(&b, &a, Span::at(2)), Ok(()));
        assert_eq!(unknowns.look(&b), a, "the older one stays");
        assert_eq!(unknowns.unify(&b, &Type::Bool, Span::at(3)), Ok(()));
        assert_eq!(unknowns.look(&a), Type::Bool);
    }

    #[test]
    fn a_type_cannot_contain_itself() {
        let mut unknowns = Unknowns::default();
        let a = unknowns.fresh(Origin::Items, Span::at(0));
        let clash = unknowns.unify(&a, &array(array(a.clone())), Span::at(1));
        assert_eq!(clash, Err(Clash::Endless));
    }

    #[test]
    fn huge_types_are_stopped() {
        let mut unknowns = Unknowns::default();
        let list: Vec<Type> = (0..1000)
            .map(|i| unknowns.fresh(Origin::Other, Span::at(i)))
            .collect();
        // Each one holds the next one twice, so the first has 2^999 parts.
        for pair in list.windows(2) {
            let inner = Box::new(pair[1].clone());
            let ty = Type::Result(inner.clone(), inner);
            // The unknown is still empty, so nothing looks too big yet.
            assert_eq!(unknowns.unify(&pair[0], &ty, Span::at(0)), Ok(()));
        }
        assert_eq!(unknowns.fill(&list[0]), Type::Error);
        assert_eq!(
            unknowns.unify(&list[0], &list[1], Span::at(0)),
            Err(Clash::Endless)
        );
    }
}
