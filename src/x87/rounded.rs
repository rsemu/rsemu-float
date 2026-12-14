//! Extended arithmetic that reports the direction of rounding for x87 C1.
//!
//! These functions take the same arguments as their counterparts in
//! [`super`]. For precision-controlled arithmetic pass [`Precision::spec`]
//! for the active control word. The kernel records the rounding decision
//! while computing the result, before a carry can change its exponent.

use super::*;

/// `a + b`, rounded to `spec`.
pub fn add_to(a: F80, b: F80, spec: Spec, env: Env) -> RoundedResult {
    binop(a, b, spec, env, |x, y, s, e| kernel::add(x, y, false, s, e))
}

/// `a - b`, rounded to `spec`.
pub fn sub_to(a: F80, b: F80, spec: Spec, env: Env) -> RoundedResult {
    binop(a, b, spec, env, |x, y, s, e| kernel::add(x, y, true, s, e))
}

/// `a * b`, rounded to `spec`.
pub fn mul_to(a: F80, b: F80, spec: Spec, env: Env) -> RoundedResult {
    binop(a, b, spec, env, kernel::mul)
}

/// `a / b`, rounded to `spec`.
pub fn div_to(a: F80, b: F80, spec: Spec, env: Env) -> RoundedResult {
    binop(a, b, spec, env, kernel::div)
}

/// The square root of `a`, rounded to `spec`.
pub fn sqrt_to(a: F80, spec: Spec, env: Env) -> RoundedResult {
    let (pa, fa) = unpack(a, env);
    let Some(pa) = pa else {
        return RoundedResult::encode(Outcome::DefaultNan, Flags::INVALID | fa, env);
    };
    let (out, f) = kernel::sqrt(pa, spec, env);
    let f = kernel::with_operand_flags(f, fa, out.is_nan(), env);
    RoundedResult::encode(out, f, env)
}

/// Round to an integral value in the environment's direction, signalling
/// inexact when the value moves — IEEE 754-2019 §5.9's `roundToIntegralExact`,
/// which is what `FRNDINT` computes.
pub fn round_to_integral(a: F80, env: Env) -> RoundedResult {
    let (pa, fa) = unpack(a, env);
    let Some(p) = pa else {
        return RoundedResult::encode(Outcome::DefaultNan, Flags::INVALID | fa, env);
    };
    match p.class {
        Class::Nan => {
            let flags = if p.snan { Flags::INVALID } else { Flags::NONE };
            RoundedResult::encode(quiet_nan(p, env), flags | fa, env)
        }
        Class::Inf => RoundedResult::encode(Outcome::Num(p.sign, Rounded::Inf), fa, env),
        // An exponent of zero or more means the last bit of the significand is
        // already worth one or more, so the value is an integer and nothing —
        // not even the rounding direction — can move it.
        _ if p.exp >= 0 => RoundedResult {
            value: a,
            flags: fa,
            rounded_up: false,
        },
        _ => match kernel::to_integer(p, env) {
            IntValue::Value {
                sign,
                magnitude,
                inexact,
                rounded_up,
            } => {
                // `to_integer` has already applied the rounding direction, so
                // what comes back is the integer; re-encoding it is exact and
                // the only flag left to report is the one it told us about.
                let (out, f) = kernel::round_exact(sign, 0, magnitude, F80::SPEC, env);
                let inx = if inexact { Flags::INEXACT } else { Flags::NONE };
                RoundedResult {
                    value: encode(out, env),
                    flags: f | inx | fa,
                    rounded_up,
                }
            }
            // Unreachable: the other two variants are a NaN and an infinity,
            // both of which returned above.
            _ => RoundedResult::encode(Outcome::DefaultNan, Flags::INVALID | fa, env),
        },
    }
}

/// Multiply by a power of two, as `FSCALE` does.
///
/// Scaling is not a multiplication by a computed constant: `2^n` is not
/// representable for most `n` a guest may ask for, and computing it first
/// would overflow where the product does not. Adding to the exponent and
/// rounding once is both exact and the only way to get `FSCALE`'s documented
/// behaviour at the ends of the range (*Intel SDM* volume 2, `FSCALE`).
pub fn scale(a: F80, by: i64, env: Env) -> RoundedResult {
    let (pa, fa) = unpack(a, env);
    let Some(p) = pa else {
        return RoundedResult::encode(Outcome::DefaultNan, Flags::INVALID | fa, env);
    };
    match p.class {
        Class::Nan => {
            let flags = if p.snan { Flags::INVALID } else { Flags::NONE };
            RoundedResult::encode(quiet_nan(p, env), flags | fa, env)
        }
        Class::Inf => RoundedResult::encode(Outcome::Num(p.sign, Rounded::Inf), fa, env),
        Class::Zero => RoundedResult::encode(Outcome::Num(p.sign, Rounded::Zero), fa, env),
        Class::Finite => {
            // Clamped far outside the exponent range rather than saturated at
            // its edge, so that a scale of a million still overflows to
            // infinity while the addition below cannot wrap.
            let by = by.clamp(-(1 << 20), 1 << 20) as i32;
            let (out, f) = kernel::round_exact(
                p.sign,
                p.exp.saturating_add(by),
                u128::from(p.frac),
                F80::SPEC,
                env,
            );
            RoundedResult::encode(out, f | fa, env)
        }
    }
}
