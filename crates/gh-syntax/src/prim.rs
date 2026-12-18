//! Built-in functions (Common Lisp names). They are ordinary names, not
//! syntax: a program may shadow them with its own definitions.

#[derive(Debug, Clone, Copy, PartialEq, Eq, Hash)]
pub enum Prim {
    // numbers
    Add,
    Sub,
    Mul,
    Inc,
    Dec,
    Mod,
    Rem,
    Floor,
    Truncate,
    Max,
    Min,
    Abs,
    NumEq,
    Lt,
    Gt,
    Le,
    Ge,
    Ne,
    Zerop,
    Plusp,
    Minusp,
    Evenp,
    Oddp,
    // logic: also logic gates on circuit inputs
    Not,
    Xor,
    Nand,
    Nor,
    Xnor,
    Eq,
    Eql,
    Equal,
    // lists
    Cons,
    Car,
    Cdr,
    Second,
    Third,
    Nth,
    Length,
    List,
    Append,
    Reverse,
    Consp,
    Atom,
    Listp,
    Numberp,
    Symbolp,
    Functionp,
    // higher order
    Funcall,
    Apply,
    Mapcar,
    Reduce,
}

use Prim::*;

/// (prim, name, min args, max args). Several names may share a prim.
const TABLE: &[(Prim, &str, usize, Option<usize>)] = &[
    (Add, "+", 0, None),
    (Sub, "-", 1, None),
    (Mul, "*", 0, None),
    (Inc, "1+", 1, Some(1)),
    (Dec, "1-", 1, Some(1)),
    (Mod, "mod", 2, Some(2)),
    (Rem, "rem", 2, Some(2)),
    (Floor, "floor", 2, Some(2)),
    (Truncate, "truncate", 2, Some(2)),
    (Max, "max", 1, None),
    (Min, "min", 1, None),
    (Abs, "abs", 1, Some(1)),
    (NumEq, "=", 1, None),
    (Lt, "<", 1, None),
    (Gt, ">", 1, None),
    (Le, "<=", 1, None),
    (Ge, ">=", 1, None),
    (Ne, "/=", 1, None),
    (Zerop, "zerop", 1, Some(1)),
    (Plusp, "plusp", 1, Some(1)),
    (Minusp, "minusp", 1, Some(1)),
    (Evenp, "evenp", 1, Some(1)),
    (Oddp, "oddp", 1, Some(1)),
    (Not, "not", 1, Some(1)),
    (Not, "null", 1, Some(1)),
    (Xor, "xor", 2, None),
    (Nand, "nand", 2, None),
    (Nor, "nor", 2, None),
    (Xnor, "xnor", 2, None),
    (Eq, "eq", 2, Some(2)),
    (Eql, "eql", 2, Some(2)),
    (Equal, "equal", 2, Some(2)),
    (Cons, "cons", 2, Some(2)),
    (Car, "car", 1, Some(1)),
    (Car, "first", 1, Some(1)),
    (Cdr, "cdr", 1, Some(1)),
    (Cdr, "rest", 1, Some(1)),
    (Second, "second", 1, Some(1)),
    (Third, "third", 1, Some(1)),
    (Nth, "nth", 2, Some(2)),
    (Length, "length", 1, Some(1)),
    (List, "list", 0, None),
    (Append, "append", 0, None),
    (Reverse, "reverse", 1, Some(1)),
    (Consp, "consp", 1, Some(1)),
    (Atom, "atom", 1, Some(1)),
    (Listp, "listp", 1, Some(1)),
    (Numberp, "numberp", 1, Some(1)),
    (Symbolp, "symbolp", 1, Some(1)),
    (Functionp, "functionp", 1, Some(1)),
    (Funcall, "funcall", 1, None),
    (Apply, "apply", 2, Some(2)),
    (Mapcar, "mapcar", 2, Some(2)),
    (Reduce, "reduce", 2, Some(2)),
];

/// Built-in constants.
pub const NIL: &str = "nil";
pub const T: &str = "t";

impl Prim {
    pub fn from_name(name: &str) -> Option<Prim> {
        TABLE.iter().find(|(_, n, ..)| *n == name).map(|(p, ..)| *p)
    }

    pub fn name(self) -> &'static str {
        TABLE.iter().find(|(p, ..)| *p == self).map(|(_, n, ..)| *n).unwrap()
    }

    /// (minimum, maximum) number of arguments; `None` = no maximum.
    pub fn arity(self) -> (usize, Option<usize>) {
        TABLE.iter().find(|(p, ..)| *p == self).map(|(_, _, lo, hi)| (*lo, *hi)).unwrap()
    }

    /// Checks an argument count; the error text says what was expected.
    pub fn check_arity(self, n: usize) -> Result<(), String> {
        let (lo, hi) = self.arity();
        if n >= lo && hi.is_none_or(|hi| n <= hi) {
            return Ok(());
        }
        let want = match hi {
            Some(h) if h == lo => format!("{lo} argument{}", if lo == 1 { "" } else { "s" }),
            Some(h) => format!("{lo} to {h} arguments"),
            None => format!("at least {lo} argument{}", if lo == 1 { "" } else { "s" }),
        };
        Err(format!("`{}` takes {want}, got {n}", self.name()))
    }

    /// Every built-in name.
    pub fn names() -> impl Iterator<Item = &'static str> {
        TABLE.iter().map(|(_, n, ..)| *n)
    }
}
