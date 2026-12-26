//! The elementary functions with the overflow or underflow exception
//! unmasked.
//!
//! The same functions as [`super`], with one more argument: `unmasked`, the
//! set of exceptions the caller has unmasked, of which only
//! [`Flags::OVERFLOW`] and [`Flags::UNDERFLOW`] are looked at. A result out
//! of range on an unmasked side is the correctly rounded value **with an
//! unbounded exponent**, its exponent then moved by
//! [`BIAS_ADJUST`](crate::x87::trapped::BIAS_ADJUST) into range — the x87
//! unit's response for a register destination (*Intel SDM* volume 1 §8.5.4
//! and §8.5.5), and the transcendentals have no other kind. See
//! [`x87::trapped`](crate::x87::trapped) for the rule and its flags; every
//! other result is exactly [`super`]'s.
//!
//! Where it matters: `sin x`, `tan x` and `2^x - 1` of a denormal are
//! themselves tiny, `atan(y/x)` and `y log2(1 + x)` follow a tiny operand
//! down, and `y log2 x` leaves the range at either end.

use super::{Elementary, Target};
use crate::x87::{F80, Precision};
use crate::{Env, Flags};

/// `pc` with `unmasked`.
fn target(pc: Precision, unmasked: Flags) -> Target {
    Target { pc, unmasked }
}

/// `sin x` — [`super::sin`].
#[must_use]
pub fn sin(a: F80, pc: Precision, env: Env, unmasked: Flags) -> Elementary {
    super::trig(a, super::Trig::Sin, target(pc, unmasked), env)
}

/// `cos x` — [`super::cos`]. Never out of range; here for symmetry.
#[must_use]
pub fn cos(a: F80, pc: Precision, env: Env, unmasked: Flags) -> Elementary {
    super::trig(a, super::Trig::Cos, target(pc, unmasked), env)
}

/// `tan x` — [`super::tan`].
#[must_use]
pub fn tan(a: F80, pc: Precision, env: Env, unmasked: Flags) -> Elementary {
    super::trig(a, super::Trig::Tan, target(pc, unmasked), env)
}

/// `2^x - 1` — [`super::exp2m1`].
#[must_use]
pub fn exp2m1(a: F80, pc: Precision, env: Env, unmasked: Flags) -> Elementary {
    super::exp2m1_to(a, target(pc, unmasked), env)
}

/// `atan(y / x)` — [`super::atan2`].
#[must_use]
pub fn atan2(y: F80, x: F80, pc: Precision, env: Env, unmasked: Flags) -> Elementary {
    super::atan2_to(y, x, target(pc, unmasked), env)
}

/// `y * log2 x` — [`super::y_log2_x`].
#[must_use]
pub fn y_log2_x(y: F80, x: F80, pc: Precision, env: Env, unmasked: Flags) -> Elementary {
    super::y_log2_x_to(y, x, target(pc, unmasked), env)
}

/// `y * log2(1 + x)` — [`super::y_log2_1p_x`].
#[must_use]
pub fn y_log2_1p_x(y: F80, x: F80, pc: Precision, env: Env, unmasked: Flags) -> Elementary {
    super::y_log2_1p_x_to(y, x, target(pc, unmasked), env)
}
