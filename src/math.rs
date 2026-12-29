//! Cross-platform deterministic floating-point math (D30, D241).
//!
//! `std`'s transcendental `f64` methods (`tanh`, `ln`, `log2`, `exp`, `cos`,
//! `powf`) call the host OS C math library (`glibc` `libm` vs Windows UCRT),
//! and `f64::powi` lowers to LLVM's `@llvm.powi.f64.i32`, both of which can
//! differ by 1 ULP across operating systems or compiler versions. Wrapping
//! pure-Rust `libm` (with `arch` disabled) and an explicit IEEE-754 integer
//! power loop keeps every floating-point operation bit-for-bit identical
//! across platforms.

/// Hyperbolic tangent, pure-Rust IEEE-754.
#[inline]
pub fn tanh(x: f64) -> f64 {
    libm::tanh(x)
}

/// Base-*e* exponential, pure-Rust IEEE-754.
#[inline]
pub fn exp(x: f64) -> f64 {
    libm::exp(x)
}

/// Natural logarithm, pure-Rust IEEE-754.
#[inline]
pub fn ln(x: f64) -> f64 {
    libm::log(x)
}

/// Base-2 logarithm, pure-Rust IEEE-754.
#[inline]
pub fn log2(x: f64) -> f64 {
    libm::log2(x)
}

/// Base-10 logarithm, pure-Rust IEEE-754.
#[inline]
pub fn log10(x: f64) -> f64 {
    libm::log10(x)
}

/// Floating-point power `x^y`, pure-Rust IEEE-754.
#[inline]
pub fn powf(x: f64, y: f64) -> f64 {
    libm::pow(x, y)
}

/// Cosine (radians), pure-Rust IEEE-754.
#[inline]
pub fn cos(x: f64) -> f64 {
    libm::cos(x)
}

/// Sine (radians), pure-Rust IEEE-754.
#[inline]
pub fn sin(x: f64) -> f64 {
    libm::sin(x)
}

/// Integer power `base^exp` via fixed-order IEEE-754 binary exponentiation,
/// avoiding `f64::powi` (`@llvm.powi.f64.i32`) variation across toolchains.
#[inline]
pub fn powi(base: f64, exp: i32) -> f64 {
    if exp == 0 {
        return 1.0;
    }
    let pow_pos = |mut b: f64, mut n: u32| -> f64 {
        let mut acc = 1.0;
        loop {
            if n & 1 != 0 {
                acc *= b;
            }
            n >>= 1;
            if n == 0 {
                break;
            }
            b *= b;
        }
        acc
    };
    let n = exp.unsigned_abs();
    let acc = pow_pos(base, n);
    if exp > 0 {
        acc
    } else if acc.is_infinite() && base.is_finite() && base != 0.0 {
        // `base^|exp|` overflowed `f64::MAX`, though `base^-|exp|` may still
        // be a representable IEEE-754 subnormal (e.g. `2.0^-1024`).
        pow_pos(1.0 / base, n)
    } else {
        1.0 / acc
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn transcendentals_match_known_identities_and_pinned_bits() {
        assert_eq!(tanh(0.0).to_bits(), 0.0f64.to_bits());
        assert_eq!(exp(0.0), 1.0);
        assert_eq!(ln(1.0), 0.0);
        assert_eq!(log2(8.0), 3.0);
        assert_eq!(log10(1000.0), 3.0);
        assert_eq!(powf(10.0, 3.0), 1000.0);
        assert_eq!(cos(0.0), 1.0);
        assert_eq!(sin(0.0), 0.0);
        assert!((exp(ln(2.5)) - 2.5).abs() < 1e-15);
        // Input that differed by 1 ULP between glibc and Windows UCRT.
        let x = f64::from_bits(0x3fef_1c74_628a_1940);
        assert_eq!(tanh(x).to_bits(), 0x3fe7_fd60_6096_a7a6);
    }

    #[test]
    fn powi_handles_zero_positive_negative_and_min_exponents() {
        assert_eq!(powi(0.97, 0), 1.0);
        assert_eq!(powi(f64::NAN, 0), 1.0);
        assert_eq!(powi(-0.0, 1).to_bits(), (-0.0f64).to_bits());
        assert_eq!(powi(3.5, 2).to_bits(), (3.5f64 * 3.5).to_bits());
        assert_eq!(powi(2.0, 10), 1024.0);
        assert_eq!(powi(2.0, -3), 0.125);
        assert_eq!(powi(2.0, -1024), f64::from_bits(1 << 50));
        assert_eq!(powi(1.0, i32::MIN), 1.0);
        assert_eq!(powi(2.0, i32::MIN), 0.0);
    }
}
