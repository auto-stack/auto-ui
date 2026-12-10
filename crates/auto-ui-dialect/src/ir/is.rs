use std::{fmt, io as stdio};

use super::{Body, Expr};

#[derive(Debug, Clone, serde::Serialize, serde::Deserialize)]
pub struct Is {
    pub target: Expr,
    pub branches: Vec<IsBranch>,
}

#[derive(Debug, Clone, serde::Serialize, serde::Deserialize)]
pub enum IsBranch {
    EqBranch(Vec<Expr>, Body),
    IfBranch(Expr, Body),
    ElseBranch(Body),
}

impl fmt::Display for Is {
    fn fmt(&self, f: &mut fmt::Formatter<'_>) -> fmt::Result {
        write!(f, "(is {} ", self.target)?;
        for (i, b) in self.branches.iter().enumerate() {
            match b {
                IsBranch::EqBranch(patterns, body) => {
                    write!(f, "(eq ")?;
                    for (i, p) in patterns.iter().enumerate() {
                        if i > 0 {
                            write!(f, "| ")?;
                        }
                        write!(f, "{} ", p)?;
                    }
                    write!(f, "{}", body)?;
                    write!(f, ")")?;
                }
                IsBranch::IfBranch(expr, body) => {
                    write!(f, "(if ")?;
                    write!(f, "{} ", expr)?;
                    write!(f, "{}", body)?;
                    write!(f, ")")?;
                }
                IsBranch::ElseBranch(body) => {
                    write!(f, "(else ")?;
                    write!(f, "{}", body)?;
                    write!(f, ")")?;
                }
            }
            if i < self.branches.len() - 1 {
                write!(f, " ")?;
            }
        }
        write!(f, ")")
    }
}

// and implementations

use auto_val::{AutoStr, Node as AutoNode};






