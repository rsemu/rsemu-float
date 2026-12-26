//! Extended arithmetic with the overflow or underflow exception unmasked.
//!
//! IEEE 754-1985 §7.3 and §7.4 let a *trapped* overflow or underflow deliver
//! the result with its exponent wrapped into range, so a handler can carry
//! on with a value that has lost no significance. The x87 unit does exactly
//! that when the exception is unmasked and the destination is a register
//! (*Intel SDM* volume 1 §8.5.4 and §8.5.5):
//!
//! * the infinitely precise result is rounded to the precision in force **as
//!   though the exponent range were unbounded** — never denormalised, never
//!   replaced by an infinity or the largest finite number;
//! * if that rounded result is above the range its exponent is lowered by
//!   [`BIAS_ADJUST`], and if it is below the range its exponent is raised by
//!   the same amount;
//! * overflow is reported with inexact only when the rounding was inexact,
//!   and underflow is reported for a result that is **tiny, inexact or not**
//!   — the masked response needs both, the unmasked one needs only tininess;
//! * [`RoundedResult::rounded_up`] is the direction of that one rounding.
//!
//! The functions here take the same arguments as their counterparts in
//! [`super::rounded`] plus `unmasked`: the set of exceptions the caller has
//! unmasked, of which only [`Flags::OVERFLOW`] and [`Flags::UNDERFLOW`] are
//! looked at. With neither set, and for every result that is in range, they
//! return exactly what the counterpart returns. A caller learns that the
//! wrapped result was delivered from the returned flags: the unmasked
//! exception is among them.
//!
//! Whether a processor *stores* that result is the caller's business: x87
//! does for a register destination and leaves a memory destination alone.
//! [`to_binary`] is for that second case, where all that changes is that a
//! tiny result is reported; [`exact`] is for a result that was computed
//! exactly somewhere else, as a remainder is. The elementary functions have
//! their own counterparts in
//! [`elementary::trapped`](crate::elementary::trapped).
//!
//! # A result still out of range
//!
//! One adjustment brings every sum, difference, product and quotient of two
//! 80-bit values into range — their exponents cannot leave
//! `[-32891, 32830]`. `FSCALE` can go further, and then the adjusted result
//! is still out of range: an infinity of the result's sign on the overflow
//! side, a zero of its sign on the underflow side (§8.5.4 and §8.5.5,
//! "massive" overflow and underflow). The manual does not say what else is
//! reported. Read back from an x86 host (AMD Zen 5), one `FSCALE` each, the
//! exception unmasked: the infinity or zero is delivered in **every**
//! rounding direction, always with inexact, and it counts as rounded up for
//! the infinity and not for the zero —
//!
//! | control word | `ST(0)`, `ST(1)` | result | status |
//! | --- | --- | --- | --- |
//! | `0A57` (up) | `1.0`, `7FFE:FFFFFFFFFFFFFFFF` | `+inf` | `OE PE`, `C1` set |
//! | `0D56` (chop) | `4016:C92269FD036FDE14`, `4012:C10AF00000000000` | `+inf` | `OE PE`, `C1` set |
//! | `0F42` (chop) | `4040:C53CD1DA2BEDF7A7`, `D56A:C410F1CF700E03E3` | `+0` | `UE PE`, `C1` clear |

use super::*;

/// What an unmasked overflow or underflow moves the exponent by:
/// `3 * 2^13`, which lands the result near the middle of the 80-bit
/// exponent range (*Intel SDM* volume 1 §8.5.4).
pub const BIAS_ADJUST: i32 = 24576;

/// `spec`'s precision with an exponent range nothing can leave.
///
/// The widest exponents anything hands the kernel are `FSCALE`'s, which
/// clamps its scale to `2^20` either way, and the elementary functions',
/// which clamp theirs to `2^24`.
pub(crate) const fn unbounded(spec: Spec) -> Spec {
    Spec {
        precision: spec.precision,
        emax: 1 << 26,
        min_ulp: -(1 << 27),
    }
}

/// Whether either of the two exceptions this module acts on is unmasked.
fn any(unmasked: Flags) -> bool {
    unmasked.contains(Flags::OVERFLOW) || unmasked.contains(Flags::UNDERFLOW)
}

/// The wrapped result, if `out` — rounded with an unbounded exponent — is
/// outside `spec`'s range on a side whose exception is unmasked.
///
/// `flags` are that rounding's: inexact or nothing, plus whatever the
/// operands reported.
pub(crate) fn wrap(
    out: Outcome,
    flags: Flags,
    spec: Spec,
    unmasked: Flags,
    env: Env,
) -> Option<RoundedResult> {
    let Outcome::Num(
        sign,
        Rounded::Finite {
            exp,
            frac,
            rounded_up,
        },
    ) = out
    else {
        return None;
    };
    let msb = 63 - frac.leading_zeros();
    let lead = exp + msb as i32;
    let (lead, raised) = if lead > spec.emax && unmasked.contains(Flags::OVERFLOW) {
        (lead - BIAS_ADJUST, Flags::OVERFLOW)
    } else if lead < spec.emin() && unmasked.contains(Flags::UNDERFLOW) {
        (lead + BIAS_ADJUST, Flags::UNDERFLOW)
    } else {
        return None;
    };
    // Still out of range after the adjustment: the infinity or the zero,
    // which is not the result and is reported as the rounding it is —
    // inexact, and up to the infinity or down to the zero whatever the
    // rounding direction.
    let massive = |out: Rounded, rounded_up: bool| RoundedResult {
        value: encode(Outcome::Num(sign, out), env),
        flags: flags | raised | Flags::INEXACT,
        rounded_up,
    };
    if lead > EMAX {
        return Some(massive(Rounded::Inf, true));
    }
    if lead < F80::SPEC.emin() {
        return Some(massive(Rounded::Zero, false));
    }
    Some(RoundedResult {
        value: F80 {
            sign_exp: (lead + BIAS) as u16 | if sign { 0x8000 } else { 0 },
            sig: frac << (63 - msb),
        },
        flags: flags | raised,
        rounded_up,
    })
}

/// Run a two-operand kernel operation, wrapping an unmasked overflow or
/// underflow.
fn binop(
    a: F80,
    b: F80,
    spec: Spec,
    env: Env,
    unmasked: Flags,
    op: fn(Parts, Parts, Spec, Env) -> (Outcome, Flags),
) -> RoundedResult {
    let masked = super::binop(a, b, spec, env, op);
    if !any(unmasked) {
        return masked;
    }
    let ((Some(pa), fa), (Some(pb), fb)) = (unpack(a, env), unpack(b, env)) else {
        return masked;
    };
    let (out, f) = op(pa, pb, unbounded(spec), env);
    let f = kernel::with_operand_flags(f, fa | fb, out.is_nan(), env);
    wrap(out, f, spec, unmasked, env).unwrap_or(masked)
}

/// `a + b`, rounded to `spec`.
pub fn add_to(a: F80, b: F80, spec: Spec, env: Env, unmasked: Flags) -> RoundedResult {
    binop(a, b, spec, env, unmasked, |x, y, s, e| {
        kernel::add(x, y, false, s, e)
    })
}

/// `a - b`, rounded to `spec`.
pub fn sub_to(a: F80, b: F80, spec: Spec, env: Env, unmasked: Flags) -> RoundedResult {
    binop(a, b, spec, env, unmasked, |x, y, s, e| {
        kernel::add(x, y, true, s, e)
    })
}

/// `a * b`, rounded to `spec`.
pub fn mul_to(a: F80, b: F80, spec: Spec, env: Env, unmasked: Flags) -> RoundedResult {
    binop(a, b, spec, env, unmasked, kernel::mul)
}

/// `a / b`, rounded to `spec`.
pub fn div_to(a: F80, b: F80, spec: Spec, env: Env, unmasked: Flags) -> RoundedResult {
    binop(a, b, spec, env, unmasked, kernel::div)
}

/// Multiply by a power of two, as `FSCALE` does.
///
/// The one operation here whose result can stay out of range after the
/// adjustment — see the module documentation.
pub fn scale(a: F80, by: i64, env: Env, unmasked: Flags) -> RoundedResult {
    let masked = rounded::scale(a, by, env);
    if !any(unmasked) {
        return masked;
    }
    let (Some(p), fa) = unpack(a, env) else {
        return masked;
    };
    if p.class != Class::Finite {
        return masked;
    }
    // The same clamp as the masked path, for the same reason.
    let by = by.clamp(-(1 << 20), 1 << 20) as i32;
    let (out, f) = kernel::round_exact(
        p.sign,
        p.exp.saturating_add(by),
        u128::from(p.frac),
        unbounded(F80::SPEC),
        env,
    );
    wrap(out, f | fa, F80::SPEC, unmasked, env).unwrap_or(masked)
}

/// Re-deliver an exact finite result the way an unmasked underflow does.
///
/// `FPREM` and `FPREM1` are exact, so their result needs no second look at
/// the operands: a result below the smallest normal is tiny, and with
/// underflow in `unmasked` it comes back with its exponent raised by
/// [`BIAS_ADJUST`] and [`Flags::UNDERFLOW`] alone. Anything else — a normal
/// number, a zero, an infinity, a NaN — comes back unchanged with no flag.
pub fn exact(v: F80, env: Env, unmasked: Flags) -> RoundedResult {
    let unchanged = RoundedResult {
        value: v,
        flags: Flags::NONE,
        rounded_up: false,
    };
    if !any(unmasked) {
        return unchanged;
    }
    let Some(p) = decode(v) else {
        return unchanged;
    };
    if p.class != Class::Finite {
        return unchanged;
    }
    let spec = unbounded(F80::SPEC);
    let (out, f) = kernel::round_exact(p.sign, p.exp, u128::from(p.frac), spec, env);
    wrap(out, f, F80::SPEC, unmasked, env).unwrap_or(unchanged)
}

/// Narrow an extended value to binary32 or binary64, rounding once, as
/// `FST m32fp` and `FST m64fp` do.
///
/// A store has nowhere to put a wrapped result, so the value is the masked
/// one, which the processor then does not store. What changes is the report:
/// with underflow in `unmasked`, a result that is tiny is an underflow even
/// when it is exact — a value that is exactly a subnormal of the destination
/// format — where [`super::to_binary`] reports nothing for it.
pub fn to_binary<F: Format>(v: F80, env: Env, unmasked: Flags) -> (u64, Flags) {
    let (bits, flags) = super::to_binary::<F>(v, env);
    if !unmasked.contains(Flags::UNDERFLOW) {
        return (bits, flags);
    }
    let (Some(p), _) = unpack(v, env) else {
        return (bits, flags);
    };
    if p.class != Class::Finite {
        return (bits, flags);
    }
    let spec = unbounded(F::SPEC);
    let (out, _) = kernel::round_exact(p.sign, p.exp, u128::from(p.frac), spec, env);
    let tiny = match out {
        Outcome::Num(_, Rounded::Finite { exp, frac, .. }) => {
            F::SPEC.emin() > exp + (63 - frac.leading_zeros()) as i32
        }
        _ => false,
    };
    if tiny {
        (bits, flags | Flags::UNDERFLOW)
    } else {
        (bits, flags)
    }
}
