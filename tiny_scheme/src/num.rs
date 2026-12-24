//! Complete R7RS-small Numeric Tower (zero external dependencies):
//! - Arbitrary-precision exact integers (`BigInt`)
//! - Exact rational numbers (`BigRat`, always normalized with `den > 0`, `gcd(|num|, den) == 1`)
//! - Inexact IEEE-754 floats (`f64`, including `+inf.0`, `-inf.0`, `+nan.0`, `-0.0`)
//! - Exact & inexact complex numbers (`SchemeNum::Complex(re, im)`)
//! - Full R7RS numeric literal parser & serializer (`parse_number`, `Display`)

use std::cmp::Ordering;
use std::fmt;

// ============================================================================
// Arbitrary-precision signed integer (base 2^32, little-endian limbs)
// ============================================================================

#[derive(Clone, Debug, PartialEq, Eq)]
pub struct BigInt {
    /// `true` if strictly negative (zero always has `neg == false` and `limbs.is_empty()`).
    pub neg: bool,
    pub limbs: Vec<u32>,
}

impl BigInt {
    pub fn zero() -> Self {
        Self {
            neg: false,
            limbs: Vec::new(),
        }
    }

    pub fn one() -> Self {
        Self {
            neg: false,
            limbs: vec![1],
        }
    }

    pub fn from_i64(n: i64) -> Self {
        if n == 0 {
            return Self::zero();
        }
        let neg = n < 0;
        let mag = n.unsigned_abs();
        let mut r = Self::from_u64(mag);
        r.neg = neg;
        r
    }

    pub fn from_u64(n: u64) -> Self {
        if n == 0 {
            return Self::zero();
        }
        let lo = n as u32;
        let hi = (n >> 32) as u32;
        let limbs = if hi == 0 { vec![lo] } else { vec![lo, hi] };
        Self { neg: false, limbs }
    }

    pub fn is_zero(&self) -> bool {
        self.limbs.is_empty()
    }

    pub fn is_one(&self) -> bool {
        !self.neg && self.limbs.len() == 1 && self.limbs[0] == 1
    }

    pub fn is_even(&self) -> bool {
        self.limbs.first().is_none_or(|&lo| lo & 1 == 0)
    }

    pub fn is_neg(&self) -> bool {
        self.neg && !self.is_zero()
    }

    pub fn is_pos(&self) -> bool {
        !self.neg && !self.is_zero()
    }

    fn normalize(&mut self) {
        while self.limbs.last() == Some(&0) {
            self.limbs.pop();
        }
        if self.limbs.is_empty() {
            self.neg = false;
        }
    }

    pub fn negate(&self) -> Self {
        if self.is_zero() {
            return Self::zero();
        }
        Self {
            neg: !self.neg,
            limbs: self.limbs.clone(),
        }
    }

    pub fn abs(&self) -> Self {
        Self {
            neg: false,
            limbs: self.limbs.clone(),
        }
    }

    pub fn to_i64(&self) -> Option<i64> {
        if self.is_zero() {
            return Some(0);
        }
        if self.limbs.len() > 2 {
            return None;
        }
        let mag = u64::from(self.limbs[0]) | (u64::from(*self.limbs.get(1).unwrap_or(&0)) << 32);
        if self.neg {
            if mag == (i64::MAX as u64) + 1 {
                Some(i64::MIN)
            } else if mag <= i64::MAX as u64 {
                Some(-(mag as i64))
            } else {
                None
            }
        } else if mag <= i64::MAX as u64 {
            Some(mag as i64)
        } else {
            None
        }
    }

    pub fn to_f64(&self) -> f64 {
        if self.is_zero() {
            return 0.0;
        }
        // Convert top limbs with exact scaling to avoid premature overflow
        let mut acc = 0.0f64;
        for &limb in self.limbs.iter().rev() {
            acc = acc * 4_294_967_296.0 + f64::from(limb);
        }
        if self.neg { -acc } else { acc }
    }

    fn cmp_mag(a: &[u32], b: &[u32]) -> Ordering {
        match a.len().cmp(&b.len()) {
            Ordering::Equal => {
                for (&x, &y) in a.iter().rev().zip(b.iter().rev()) {
                    match x.cmp(&y) {
                        Ordering::Equal => continue,
                        ord => return ord,
                    }
                }
                Ordering::Equal
            }
            ord => ord,
        }
    }

    fn add_mag(a: &[u32], b: &[u32]) -> Vec<u32> {
        let n = a.len().max(b.len());
        let mut out = Vec::with_capacity(n + 1);
        let mut carry = 0u64;
        for i in 0..n {
            let av = u64::from(*a.get(i).unwrap_or(&0));
            let bv = u64::from(*b.get(i).unwrap_or(&0));
            let s = av + bv + carry;
            out.push(s as u32);
            carry = s >> 32;
        }
        if carry != 0 {
            out.push(carry as u32);
        }
        out
    }

    /// Requires `cmp_mag(a, b) != Less`.
    fn sub_mag(a: &[u32], b: &[u32]) -> Vec<u32> {
        let mut out = Vec::with_capacity(a.len());
        let mut borrow = 0i64;
        for (i, &aw) in a.iter().enumerate() {
            let av = i64::from(aw);
            let bv = i64::from(*b.get(i).unwrap_or(&0));
            let mut diff = av - bv - borrow;
            if diff < 0 {
                diff += 1i64 << 32;
                borrow = 1;
            } else {
                borrow = 0;
            }
            out.push(diff as u32);
        }
        while out.last() == Some(&0) {
            out.pop();
        }
        out
    }

    pub fn add(&self, other: &Self) -> Self {
        if self.neg == other.neg {
            let mut r = Self {
                neg: self.neg,
                limbs: Self::add_mag(&self.limbs, &other.limbs),
            };
            r.normalize();
            r
        } else {
            match Self::cmp_mag(&self.limbs, &other.limbs) {
                Ordering::Equal => Self::zero(),
                Ordering::Greater => {
                    let mut r = Self {
                        neg: self.neg,
                        limbs: Self::sub_mag(&self.limbs, &other.limbs),
                    };
                    r.normalize();
                    r
                }
                Ordering::Less => {
                    let mut r = Self {
                        neg: other.neg,
                        limbs: Self::sub_mag(&other.limbs, &self.limbs),
                    };
                    r.normalize();
                    r
                }
            }
        }
    }

    pub fn sub(&self, other: &Self) -> Self {
        self.add(&other.negate())
    }

    pub fn mul(&self, other: &Self) -> Self {
        if self.is_zero() || other.is_zero() {
            return Self::zero();
        }
        let mut out = vec![0u32; self.limbs.len() + other.limbs.len()];
        for (i, &a) in self.limbs.iter().enumerate() {
            let mut carry = 0u64;
            for (j, &b) in other.limbs.iter().enumerate() {
                let prod = u64::from(a) * u64::from(b) + u64::from(out[i + j]) + carry;
                out[i + j] = prod as u32;
                carry = prod >> 32;
            }
            out[i + other.limbs.len()] = carry as u32;
        }
        let mut r = Self {
            neg: self.neg != other.neg,
            limbs: out,
        };
        r.normalize();
        r
    }

    pub fn mul_u32(&self, k: u32) -> Self {
        if self.is_zero() || k == 0 {
            return Self::zero();
        }
        let mut out = Vec::with_capacity(self.limbs.len() + 1);
        let mut carry = 0u64;
        for &a in &self.limbs {
            let p = u64::from(a) * u64::from(k) + carry;
            out.push(p as u32);
            carry = p >> 32;
        }
        if carry != 0 {
            out.push(carry as u32);
        }
        Self {
            neg: self.neg,
            limbs: out,
        }
    }

    pub fn add_u32_mag(&mut self, k: u32) {
        if k == 0 {
            return;
        }
        let mut carry = u64::from(k);
        for limb in &mut self.limbs {
            let s = u64::from(*limb) + carry;
            *limb = s as u32;
            carry = s >> 32;
            if carry == 0 {
                return;
            }
        }
        if carry != 0 {
            self.limbs.push(carry as u32);
        }
    }

    pub fn div_rem_u32(&self, d: u32) -> (Self, u32) {
        let mut q = vec![0u32; self.limbs.len()];
        let mut rem = 0u64;
        let dv = u64::from(d);
        for i in (0..self.limbs.len()).rev() {
            let cur = (rem << 32) | u64::from(self.limbs[i]);
            q[i] = (cur / dv) as u32;
            rem = cur % dv;
        }
        let mut res = Self {
            neg: self.neg,
            limbs: q,
        };
        res.normalize();
        (res, rem as u32)
    }

    pub fn bit_len(&self) -> usize {
        match self.limbs.last() {
            None => 0,
            Some(&top) => (self.limbs.len() - 1) * 32 + (32 - top.leading_zeros() as usize),
        }
    }

    pub fn shl_bits(&self, bits: usize) -> Self {
        if self.is_zero() || bits == 0 {
            return self.clone();
        }
        let word_shift = bits / 32;
        let bit_shift = bits % 32;
        let mut out = vec![0u32; word_shift + self.limbs.len() + usize::from(bit_shift > 0)];
        if bit_shift == 0 {
            out[word_shift..word_shift + self.limbs.len()].copy_from_slice(&self.limbs);
        } else {
            let mut carry = 0u32;
            for (i, &w) in self.limbs.iter().enumerate() {
                out[word_shift + i] = (w << bit_shift) | carry;
                carry = w >> (32 - bit_shift);
            }
            if carry != 0 {
                out[word_shift + self.limbs.len()] = carry;
            }
        }
        let mut r = Self {
            neg: self.neg,
            limbs: out,
        };
        r.normalize();
        r
    }

    pub fn shr_bits(&self, bits: usize) -> Self {
        if self.is_zero() || bits == 0 {
            return self.clone();
        }
        let word_shift = bits / 32;
        if word_shift >= self.limbs.len() {
            return Self::zero();
        }
        let bit_shift = bits % 32;
        let mut out = Vec::with_capacity(self.limbs.len() - word_shift);
        if bit_shift == 0 {
            out.extend_from_slice(&self.limbs[word_shift..]);
        } else {
            for i in word_shift..self.limbs.len() {
                let lo = self.limbs[i] >> bit_shift;
                let hi = self.limbs.get(i + 1).map_or(0, |&w| w << (32 - bit_shift));
                out.push(lo | hi);
            }
        }
        let mut r = Self {
            neg: self.neg,
            limbs: out,
        };
        r.normalize();
        r
    }

    /// Truncating division returning `(quotient, remainder)` where `self == q * other + r`
    /// and `r` has the same sign as `self` (R7RS `quotient` & `remainder`!).
    pub fn div_rem(&self, other: &Self) -> Option<(Self, Self)> {
        if other.is_zero() {
            return None;
        }
        if self.is_zero() {
            return Some((Self::zero(), Self::zero()));
        }
        let cmp = Self::cmp_mag(&self.limbs, &other.limbs);
        if cmp == Ordering::Less {
            return Some((Self::zero(), self.clone()));
        }
        if cmp == Ordering::Equal {
            let mut q = Self::one();
            q.neg = self.neg != other.neg;
            return Some((q, Self::zero()));
        }
        if other.limbs.len() == 1 {
            let (mut q, rem_u32) = self.div_rem_u32(other.limbs[0]);
            q.neg = self.neg != other.neg && !q.is_zero();
            let mut r = Self::from_u64(u64::from(rem_u32));
            r.neg = self.neg && !r.is_zero();
            return Some((q, r));
        }

        // Knuth-style binary long division on magnitudes (fast & simple for all sizes)
        let a_abs = self.abs();
        let b_abs = other.abs();
        let shift = a_abs.bit_len() - b_abs.bit_len();
        let mut rem = a_abs;
        let mut q = Self::zero();
        let mut d = b_abs.shl_bits(shift);
        for bit in (0..=shift).rev() {
            if rem >= d {
                rem = rem.sub(&d);
                let w = bit / 32;
                if q.limbs.len() <= w {
                    q.limbs.resize(w + 1, 0);
                }
                q.limbs[w] |= 1u32 << (bit % 32);
            }
            if bit > 0 {
                d = d.shr_bits(1);
            }
        }
        q.neg = self.neg != other.neg;
        q.normalize();
        rem.neg = self.neg;
        rem.normalize();
        Some((q, rem))
    }

    pub fn gcd(&self, other: &Self) -> Self {
        let mut a = self.abs();
        let mut b = other.abs();
        while !b.is_zero() {
            let (_, r) = a.div_rem(&b).expect("nonzero b");
            a = b;
            b = r;
        }
        a
    }

    pub fn pow_u32(&self, mut exp: u32) -> Self {
        let mut base = self.clone();
        let mut acc = Self::one();
        while exp > 0 {
            if exp & 1 == 1 {
                acc = acc.mul(&base);
            }
            exp >>= 1;
            if exp > 0 {
                base = base.mul(&base);
            }
        }
        acc
    }

    /// Exact integer square root for non-negative `self`: returns `(s, r)` where `self = s^2 + r` and `0 <= r < 2s + 1`.
    pub fn isqrt(&self) -> Option<(Self, Self)> {
        if self.is_neg() {
            return None;
        }
        if self.is_zero() {
            return Some((Self::zero(), Self::zero()));
        }
        let bits = self.bit_len();
        let mut x = Self::one().shl_bits(bits.div_ceil(2));
        loop {
            let (q, _) = self.div_rem(&x).expect("x > 0");
            let next = x.add(&q).shr_bits(1);
            if next >= x {
                let rem = self.sub(&x.mul(&x));
                return Some((x, rem));
            }
            x = next;
        }
    }

    pub fn from_str_radix(s: &str, radix: u32) -> Option<Self> {
        if !(2..=36).contains(&radix) || s.is_empty() {
            return None;
        }
        let (neg, digits) = if let Some(r) = s.strip_prefix('-') {
            (true, r)
        } else if let Some(r) = s.strip_prefix('+') {
            (false, r)
        } else {
            (false, s)
        };
        if digits.is_empty() {
            return None;
        }
        let mut acc = Self::zero();
        for ch in digits.chars() {
            let d = ch.to_digit(radix)?;
            acc = acc.mul_u32(radix);
            acc.add_u32_mag(d);
        }
        acc.neg = neg && !acc.is_zero();
        Some(acc)
    }

    pub fn to_str_radix(&self, radix: u32) -> String {
        if self.is_zero() {
            return "0".into();
        }
        let mut cur = self.abs();
        let mut digits = Vec::new();
        while !cur.is_zero() {
            let (q, r) = cur.div_rem_u32(radix);
            digits.push(char::from_digit(r, radix).expect("valid digit"));
            cur = q;
        }
        if self.neg {
            digits.push('-');
        }
        digits.into_iter().rev().collect()
    }
}

impl Ord for BigInt {
    fn cmp(&self, other: &Self) -> Ordering {
        match (self.is_neg(), other.is_neg()) {
            (true, false) => Ordering::Less,
            (false, true) => Ordering::Greater,
            (false, false) => Self::cmp_mag(&self.limbs, &other.limbs),
            (true, true) => Self::cmp_mag(&other.limbs, &self.limbs),
        }
    }
}

impl PartialOrd for BigInt {
    fn partial_cmp(&self, other: &Self) -> Option<Ordering> {
        Some(self.cmp(other))
    }
}

impl fmt::Display for BigInt {
    fn fmt(&self, f: &mut fmt::Formatter<'_>) -> fmt::Result {
        f.write_str(&self.to_str_radix(10))
    }
}

// ============================================================================
// Exact rational number (`BigRat`: `num / den`, `den > 0`, reduced by gcd)
// ============================================================================

#[derive(Clone, Debug, PartialEq, Eq)]
pub struct BigRat {
    pub num: BigInt,
    pub den: BigInt,
}

impl BigRat {
    pub fn from_int(n: BigInt) -> Self {
        Self {
            num: n,
            den: BigInt::one(),
        }
    }

    pub fn from_i64(n: i64) -> Self {
        Self::from_int(BigInt::from_i64(n))
    }

    pub fn new(mut num: BigInt, mut den: BigInt) -> Option<Self> {
        if den.is_zero() {
            return None;
        }
        if num.is_zero() {
            return Some(Self::from_i64(0));
        }
        if den.is_neg() {
            num = num.negate();
            den = den.negate();
        }
        let g = num.gcd(&den);
        if !g.is_one() {
            num = num.div_rem(&g)?.0;
            den = den.div_rem(&g)?.0;
        }
        Some(Self { num, den })
    }

    /// Exact conversion of a finite IEEE-754 `f64` into `BigRat` (`mantissa * 2^exp`).
    pub fn from_f64_exact(f: f64) -> Option<Self> {
        if !f.is_finite() {
            return None;
        }
        if f == 0.0 {
            return Some(Self::from_i64(0));
        }
        let bits = f.to_bits();
        let neg = (bits >> 63) != 0;
        let exp_bits = ((bits >> 52) & 0x7ff) as i32;
        let frac = bits & ((1u64 << 52) - 1);
        let (mant, exp) = if exp_bits == 0 {
            (frac, 1 - 1023 - 52)
        } else {
            (frac | (1u64 << 52), exp_bits - 1023 - 52)
        };
        let mut m = BigInt::from_u64(mant);
        m.neg = neg;
        if exp >= 0 {
            Some(Self::from_int(m.shl_bits(exp as usize)))
        } else {
            let d = BigInt::one().shl_bits((-exp) as usize);
            Self::new(m, d)
        }
    }

    pub fn is_zero(&self) -> bool {
        self.num.is_zero()
    }

    pub fn is_int(&self) -> bool {
        self.den.is_one()
    }

    pub fn is_neg(&self) -> bool {
        self.num.is_neg()
    }

    pub fn is_pos(&self) -> bool {
        self.num.is_pos()
    }

    pub fn negate(&self) -> Self {
        Self {
            num: self.num.negate(),
            den: self.den.clone(),
        }
    }

    pub fn abs(&self) -> Self {
        Self {
            num: self.num.abs(),
            den: self.den.clone(),
        }
    }

    pub fn add(&self, other: &Self) -> Self {
        if self.den == other.den {
            Self::new(self.num.add(&other.num), self.den.clone()).expect("nonzero den")
        } else {
            let num = self.num.mul(&other.den).add(&other.num.mul(&self.den));
            let den = self.den.mul(&other.den);
            Self::new(num, den).expect("nonzero den")
        }
    }

    pub fn sub(&self, other: &Self) -> Self {
        self.add(&other.negate())
    }

    pub fn mul(&self, other: &Self) -> Self {
        Self::new(self.num.mul(&other.num), self.den.mul(&other.den)).expect("nonzero den")
    }

    pub fn div(&self, other: &Self) -> Option<Self> {
        if other.is_zero() {
            return None;
        }
        Self::new(self.num.mul(&other.den), self.den.mul(&other.num))
    }

    pub fn to_f64(&self) -> f64 {
        if self.is_zero() {
            return 0.0;
        }
        if self.is_int() {
            return self.num.to_f64();
        }
        // High-precision shift so huge numerator/denominator pairs don't overflow f64 to NaN!
        let neg = self.num.is_neg();
        let n = self.num.abs();
        let d = self.den.abs();
        let nb = n.bit_len() as isize;
        let db = d.bit_len() as isize;
        let shift = (db - nb + 64).clamp(-1024, 2048);
        let (q, _) = if shift >= 0 {
            n.shl_bits(shift as usize).div_rem(&d).expect("d > 0")
        } else {
            n.div_rem(&d.shl_bits((-shift) as usize)).expect("d > 0")
        };
        let val = q.to_f64() * 2.0f64.powi(-(shift as i32));
        if neg { -val } else { val }
    }

    pub fn floor(&self) -> BigInt {
        if self.is_int() {
            return self.num.clone();
        }
        let (q, r) = self.num.div_rem(&self.den).expect("den > 0");
        if r.is_neg() { q.sub(&BigInt::one()) } else { q }
    }

    pub fn ceiling(&self) -> BigInt {
        if self.is_int() {
            return self.num.clone();
        }
        let (q, r) = self.num.div_rem(&self.den).expect("den > 0");
        if r.is_pos() { q.add(&BigInt::one()) } else { q }
    }

    pub fn truncate(&self) -> BigInt {
        if self.is_int() {
            return self.num.clone();
        }
        self.num.div_rem(&self.den).expect("den > 0").0
    }

    /// R7RS round-to-even (banker's rounding)!
    pub fn round(&self) -> BigInt {
        if self.is_int() {
            return self.num.clone();
        }
        let (q, r) = self.num.div_rem(&self.den).expect("den > 0");
        let two_r = r.abs().shl_bits(1);
        match two_r.cmp(&self.den) {
            Ordering::Less => q,
            Ordering::Greater => {
                if self.num.is_neg() {
                    q.sub(&BigInt::one())
                } else {
                    q.add(&BigInt::one())
                }
            }
            Ordering::Equal => {
                if q.is_even() {
                    q
                } else if self.num.is_neg() {
                    q.sub(&BigInt::one())
                } else {
                    q.add(&BigInt::one())
                }
            }
        }
    }

    /// R7RS `rationalize`: simplest rational within `delta` of `self` (continued fractions).
    pub fn rationalize(&self, delta: &Self) -> Self {
        let d = delta.abs();
        let lo = self.sub(&d);
        let hi = self.add(&d);
        if lo.is_neg() && hi.is_pos() || lo.is_zero() || hi.is_zero() {
            return Self::from_i64(0);
        }
        if hi.is_neg() {
            return simplest_between(&hi.negate(), &lo.negate()).negate();
        }
        simplest_between(&lo, &hi)
    }

    pub fn pow_int(&self, exp: &BigInt) -> Option<Self> {
        if exp.is_zero() {
            return Some(Self::from_i64(1));
        }
        let e = exp.abs().to_i64()?;
        if e > 100_000 {
            return None;
        }
        let eu = e as u32;
        if exp.is_neg() {
            if self.is_zero() {
                return None;
            }
            Self::new(self.den.pow_u32(eu), self.num.pow_u32(eu))
        } else {
            Self::new(self.num.pow_u32(eu), self.den.pow_u32(eu))
        }
    }
}

fn simplest_between(x: &BigRat, y: &BigRat) -> BigRat {
    // Both x, y > 0 with x <= y
    let fx = x.floor();
    let fy = y.floor();
    if fx != fy {
        // An integer exists in [x, y]; pick `x.ceiling()`
        return BigRat::from_int(x.ceiling());
    }
    let rx = x.sub(&BigRat::from_int(fx.clone()));
    if rx.is_zero() {
        return BigRat::from_int(fx);
    }
    let ry = y.sub(&BigRat::from_int(fy));
    let inv_y = BigRat::from_i64(1).div(&ry).expect("ry > 0");
    let inv_x = BigRat::from_i64(1).div(&rx).expect("rx > 0");
    let sub = simplest_between(&inv_y, &inv_x);
    BigRat::from_int(fx).add(&BigRat::from_i64(1).div(&sub).expect("sub > 0"))
}

impl Ord for BigRat {
    fn cmp(&self, other: &Self) -> Ordering {
        self.num.mul(&other.den).cmp(&other.num.mul(&self.den))
    }
}

impl PartialOrd for BigRat {
    fn partial_cmp(&self, other: &Self) -> Option<Ordering> {
        Some(self.cmp(other))
    }
}

impl fmt::Display for BigRat {
    fn fmt(&self, f: &mut fmt::Formatter<'_>) -> fmt::Result {
        if self.is_int() {
            write!(f, "{}", self.num)
        } else {
            write!(f, "{}/{}", self.num, self.den)
        }
    }
}

// ============================================================================
// Real (`Exact(BigRat)` | `Inexact(f64)`) & Complex (`SchemeNum`)
// ============================================================================

#[derive(Clone, Debug)]
pub enum Real {
    Exact(BigRat),
    Inexact(f64),
}

impl Real {
    pub fn zero_exact() -> Self {
        Self::Exact(BigRat::from_i64(0))
    }

    pub fn from_i64(n: i64) -> Self {
        Self::Exact(BigRat::from_i64(n))
    }

    pub fn is_exact(&self) -> bool {
        matches!(self, Self::Exact(_))
    }

    pub fn is_inexact(&self) -> bool {
        matches!(self, Self::Inexact(_))
    }

    pub fn is_zero(&self) -> bool {
        match self {
            Self::Exact(r) => r.is_zero(),
            Self::Inexact(f) => *f == 0.0,
        }
    }

    pub fn is_exact_zero(&self) -> bool {
        matches!(self, Self::Exact(r) if r.is_zero())
    }

    pub fn is_finite(&self) -> bool {
        match self {
            Self::Exact(_) => true,
            Self::Inexact(f) => f.is_finite(),
        }
    }

    pub fn is_infinite(&self) -> bool {
        matches!(self, Self::Inexact(f) if f.is_infinite())
    }

    pub fn is_nan(&self) -> bool {
        matches!(self, Self::Inexact(f) if f.is_nan())
    }

    pub fn is_integer(&self) -> bool {
        match self {
            Self::Exact(r) => r.is_int(),
            Self::Inexact(f) => f.is_finite() && f.fract() == 0.0,
        }
    }

    pub fn to_f64(&self) -> f64 {
        match self {
            Self::Exact(r) => r.to_f64(),
            Self::Inexact(f) => *f,
        }
    }

    pub fn to_exact(&self) -> Option<BigRat> {
        match self {
            Self::Exact(r) => Some(r.clone()),
            Self::Inexact(f) => BigRat::from_f64_exact(*f),
        }
    }

    pub fn to_inexact(&self) -> Self {
        Self::Inexact(self.to_f64())
    }

    pub fn negate(&self) -> Self {
        match self {
            Self::Exact(r) => Self::Exact(r.negate()),
            Self::Inexact(f) => Self::Inexact(-f),
        }
    }

    pub fn abs(&self) -> Self {
        match self {
            Self::Exact(r) => Self::Exact(r.abs()),
            Self::Inexact(f) => Self::Inexact(f.abs()),
        }
    }

    pub fn add(&self, other: &Self) -> Self {
        match (self, other) {
            (Self::Exact(a), Self::Exact(b)) => Self::Exact(a.add(b)),
            _ => Self::Inexact(self.to_f64() + other.to_f64()),
        }
    }

    pub fn sub(&self, other: &Self) -> Self {
        match (self, other) {
            (Self::Exact(a), Self::Exact(b)) => Self::Exact(a.sub(b)),
            _ => Self::Inexact(self.to_f64() - other.to_f64()),
        }
    }

    pub fn mul(&self, other: &Self) -> Self {
        match (self, other) {
            (Self::Exact(a), Self::Exact(b)) => Self::Exact(a.mul(b)),
            _ => Self::Inexact(self.to_f64() * other.to_f64()),
        }
    }

    pub fn div(&self, other: &Self) -> Option<Self> {
        match (self, other) {
            (Self::Exact(a), Self::Exact(b)) => a.div(b).map(Self::Exact),
            _ => Some(Self::Inexact(self.to_f64() / other.to_f64())),
        }
    }

    /// Mathematically exact R7RS comparison even between huge `BigRat` and `f64`!
    pub fn cmp_real(&self, other: &Self) -> Option<Ordering> {
        if self.is_nan() || other.is_nan() {
            return None;
        }
        match (self, other) {
            (Self::Exact(a), Self::Exact(b)) => Some(a.cmp(b)),
            (Self::Inexact(a), Self::Inexact(b)) => a.partial_cmp(b),
            (Self::Exact(a), Self::Inexact(b)) => {
                if b.is_infinite() {
                    return Some(if *b > 0.0 {
                        Ordering::Less
                    } else {
                        Ordering::Greater
                    });
                }
                let rb = BigRat::from_f64_exact(*b)?;
                Some(a.cmp(&rb))
            }
            (Self::Inexact(a), Self::Exact(b)) => {
                if a.is_infinite() {
                    return Some(if *a > 0.0 {
                        Ordering::Greater
                    } else {
                        Ordering::Less
                    });
                }
                let ra = BigRat::from_f64_exact(*a)?;
                Some(ra.cmp(b))
            }
        }
    }

    pub fn eqv(&self, other: &Self) -> bool {
        match (self, other) {
            (Self::Exact(a), Self::Exact(b)) => a == b,
            (Self::Inexact(a), Self::Inexact(b)) => {
                if a.is_nan() && b.is_nan() {
                    true
                } else {
                    a == b
                }
            }
            _ => false,
        }
    }
}

pub fn format_f64_r7rs(f: f64) -> String {
    if f.is_nan() {
        return "+nan.0".into();
    }
    if f.is_infinite() {
        return if f.is_sign_positive() {
            "+inf.0".into()
        } else {
            "-inf.0".into()
        };
    }
    if f == 0.0 {
        return if f.is_sign_negative() {
            "-0.0".into()
        } else {
            "0.0".into()
        };
    }
    let a = f.abs();
    if !(1e-6..1e15).contains(&a) {
        // Scientific notation for very large / subnormal floats: ensure `e+` for positive exp
        // and `.0` if mantissa has no decimal point (e.g. `5.0e-324`, `1.7976931348623157e+308`)!
        let raw = format!("{f:e}");
        if let Some((mant, exp)) = raw.split_once('e') {
            let mant_f = if mant.contains('.') {
                mant.to_string()
            } else {
                format!("{mant}.0")
            };
            let exp_f = if exp.starts_with('-') {
                exp.to_string()
            } else {
                format!("+{exp}")
            };
            return format!("{mant_f}e{exp_f}");
        }
        return raw;
    }
    let s = format!("{f}");
    if s.contains('.') || s.contains('e') || s.contains('E') {
        s
    } else {
        format!("{s}.0")
    }
}

impl fmt::Display for Real {
    fn fmt(&self, f: &mut fmt::Formatter<'_>) -> fmt::Result {
        match self {
            Self::Exact(r) => write!(f, "{r}"),
            Self::Inexact(x) => f.write_str(&format_f64_r7rs(*x)),
        }
    }
}

/// Complete R7RS number: either a `Real` or a `Complex(re, im)` with non-exact-zero `im`.
#[derive(Clone, Debug)]
pub enum SchemeNum {
    Real(Real),
    Complex(Real, Real),
}

impl SchemeNum {
    pub fn from_i64(n: i64) -> Self {
        Self::Real(Real::from_i64(n))
    }

    pub fn from_f64(f: f64) -> Self {
        Self::Real(Real::Inexact(f))
    }

    pub fn from_rat(r: BigRat) -> Self {
        Self::Real(Real::Exact(r))
    }

    pub fn make_rectangular(re: Real, im: Real) -> Self {
        if im.is_exact_zero() {
            Self::Real(re)
        } else {
            Self::Complex(re, im)
        }
    }

    pub fn real_part(&self) -> Real {
        match self {
            Self::Real(r) => r.clone(),
            Self::Complex(re, _) => re.clone(),
        }
    }

    pub fn imag_part(&self) -> Real {
        match self {
            Self::Real(_) => Real::zero_exact(),
            Self::Complex(_, im) => im.clone(),
        }
    }

    pub fn is_real(&self) -> bool {
        match self {
            Self::Real(_) => true,
            // R7RS: `-2.5+0.0i` is NOT real (inexact imaginary part), whereas `3+0i` collapses to `Real`.
            Self::Complex(_, im) => im.is_exact_zero(),
        }
    }

    pub fn is_rational(&self) -> bool {
        match self {
            Self::Real(r) => r.is_finite(),
            Self::Complex(_, _) => false,
        }
    }

    pub fn is_integer(&self) -> bool {
        match self {
            Self::Real(r) => r.is_integer(),
            Self::Complex(_, _) => false,
        }
    }

    pub fn is_exact(&self) -> bool {
        match self {
            Self::Real(r) => r.is_exact(),
            Self::Complex(re, im) => re.is_exact() && im.is_exact(),
        }
    }

    pub fn is_inexact(&self) -> bool {
        !self.is_exact()
    }

    pub fn is_exact_integer(&self) -> bool {
        matches!(self, Self::Real(Real::Exact(r)) if r.is_int())
    }

    pub fn is_finite(&self) -> bool {
        match self {
            Self::Real(r) => r.is_finite(),
            Self::Complex(re, im) => re.is_finite() && im.is_finite(),
        }
    }

    pub fn is_infinite(&self) -> bool {
        match self {
            Self::Real(r) => r.is_infinite(),
            Self::Complex(re, im) => re.is_infinite() || im.is_infinite(),
        }
    }

    pub fn is_nan(&self) -> bool {
        match self {
            Self::Real(r) => r.is_nan(),
            Self::Complex(re, im) => re.is_nan() || im.is_nan(),
        }
    }

    pub fn is_zero(&self) -> bool {
        match self {
            Self::Real(r) => r.is_zero(),
            Self::Complex(re, im) => re.is_zero() && im.is_zero(),
        }
    }

    pub fn to_i64(&self) -> Option<i64> {
        match self {
            Self::Real(Real::Exact(r)) if r.is_int() => r.num.to_i64(),
            _ => None,
        }
    }

    pub fn as_real(&self) -> Option<&Real> {
        match self {
            Self::Real(r) => Some(r),
            Self::Complex(_, _) => None,
        }
    }

    pub fn to_exact(&self) -> Option<Self> {
        match self {
            Self::Real(r) => r.to_exact().map(Self::from_rat),
            Self::Complex(re, im) => {
                let er = Real::Exact(re.to_exact()?);
                let ei = Real::Exact(im.to_exact()?);
                Some(Self::make_rectangular(er, ei))
            }
        }
    }

    pub fn to_inexact(&self) -> Self {
        match self {
            Self::Real(r) => Self::Real(r.to_inexact()),
            Self::Complex(re, im) => Self::Complex(re.to_inexact(), im.to_inexact()),
        }
    }

    pub fn negate(&self) -> Self {
        match self {
            Self::Real(r) => Self::Real(r.negate()),
            Self::Complex(re, im) => Self::make_rectangular(re.negate(), im.negate()),
        }
    }

    pub fn add(&self, other: &Self) -> Self {
        match (self, other) {
            (Self::Real(a), Self::Real(b)) => Self::Real(a.add(b)),
            _ => Self::make_rectangular(
                self.real_part().add(&other.real_part()),
                self.imag_part().add(&other.imag_part()),
            ),
        }
    }

    pub fn sub(&self, other: &Self) -> Self {
        match (self, other) {
            (Self::Real(a), Self::Real(b)) => Self::Real(a.sub(b)),
            _ => Self::make_rectangular(
                self.real_part().sub(&other.real_part()),
                self.imag_part().sub(&other.imag_part()),
            ),
        }
    }

    pub fn mul(&self, other: &Self) -> Self {
        match (self, other) {
            (Self::Real(a), Self::Real(b)) => Self::Real(a.mul(b)),
            _ => {
                let (a, b) = (self.real_part(), self.imag_part());
                let (c, d) = (other.real_part(), other.imag_part());
                // (a + bi)(c + di) = (ac - bd) + (ad + bc)i
                let re = a.mul(&c).sub(&b.mul(&d));
                let im = a.mul(&d).add(&b.mul(&c));
                Self::make_rectangular(re, im)
            }
        }
    }

    pub fn div(&self, other: &Self) -> Option<Self> {
        match (self, other) {
            (Self::Real(a), Self::Real(b)) => a.div(b).map(Self::Real),
            _ => {
                let (a, b) = (self.real_part(), self.imag_part());
                let (c, d) = (other.real_part(), other.imag_part());
                let denom = c.mul(&c).add(&d.mul(&d));
                let re = a.mul(&c).add(&b.mul(&d)).div(&denom)?;
                let im = b.mul(&c).sub(&a.mul(&d)).div(&denom)?;
                Some(Self::make_rectangular(re, im))
            }
        }
    }

    pub fn num_eq(&self, other: &Self) -> bool {
        if self.is_nan() || other.is_nan() {
            return false;
        }
        self.real_part().cmp_real(&other.real_part()) == Some(Ordering::Equal)
            && self.imag_part().cmp_real(&other.imag_part()) == Some(Ordering::Equal)
    }

    pub fn eqv(&self, other: &Self) -> bool {
        match (self, other) {
            (Self::Real(a), Self::Real(b)) => a.eqv(b),
            (Self::Complex(a1, b1), Self::Complex(a2, b2)) => a1.eqv(a2) && b1.eqv(b2),
            _ => false,
        }
    }

    pub fn magnitude(&self) -> Real {
        match self {
            Self::Real(r) => r.abs(),
            Self::Complex(re, im) => Real::Inexact(re.to_f64().hypot(im.to_f64())),
        }
    }

    pub fn angle(&self) -> Real {
        Real::Inexact(self.imag_part().to_f64().atan2(self.real_part().to_f64()))
    }

    pub fn sqrt(&self) -> Self {
        match self {
            Self::Real(r) => {
                let x = r.to_f64();
                if x >= 0.0 {
                    if let Real::Exact(rat) = r
                        && let (Some((sn, rn)), Some((sd, rd))) = (rat.num.isqrt(), rat.den.isqrt())
                        && rn.is_zero()
                        && rd.is_zero()
                        && let Some(exact_res) = BigRat::new(sn, sd)
                    {
                        return Self::from_rat(exact_res);
                    }
                    Self::from_f64(x.sqrt())
                } else {
                    Self::Complex(Real::Inexact(0.0), Real::Inexact((-x).sqrt()))
                }
            }
            Self::Complex(re, im) => {
                let a = re.to_f64();
                let b = im.to_f64();
                let r = a.hypot(b);
                let u = ((r + a) / 2.0).max(0.0).sqrt();
                let v = ((r - a) / 2.0).max(0.0).sqrt();
                let signed_v = if b < 0.0 { -v } else { v };
                Self::Complex(Real::Inexact(u), Real::Inexact(signed_v))
            }
        }
    }
}

impl fmt::Display for SchemeNum {
    fn fmt(&self, f: &mut fmt::Formatter<'_>) -> fmt::Result {
        match self {
            Self::Real(r) => write!(f, "{r}"),
            Self::Complex(re, im) => {
                write!(f, "{re}")?;
                let im_s = format!("{im}");
                if im_s.starts_with('+') || im_s.starts_with('-') {
                    write!(f, "{im_s}i")
                } else {
                    write!(f, "+{im_s}i")
                }
            }
        }
    }
}

// ============================================================================
// Full R7RS numeric literal parser (`parse_number`)
// ============================================================================

/// Parse an R7RS-small numeric literal (prefixes `#e`/`#i`/`#b`/`#o`/`#d`/`#x`,
/// exact integers & rationals, decimals with `e/s/f/d/l`, `+inf.0`/`-inf.0`/`+nan.0`,
/// and rectangular/polar complex numbers).
pub fn parse_number(input: &str, default_radix: u32) -> Option<SchemeNum> {
    let mut s = input.trim();
    if s.is_empty() {
        return None;
    }
    let mut radix: Option<u32> = None;
    let mut exactness: Option<bool> = None; // Some(true) = #e, Some(false) = #i

    for _ in 0..2 {
        if let Some(rest) = s.strip_prefix('#') {
            let mut chars = rest.chars();
            let flag = chars.next()?.to_ascii_lowercase();
            let after = chars.as_str();
            match flag {
                'e' if exactness.is_none() => {
                    exactness = Some(true);
                    s = after;
                }
                'i' if exactness.is_none() => {
                    exactness = Some(false);
                    s = after;
                }
                'b' if radix.is_none() => {
                    radix = Some(2);
                    s = after;
                }
                'o' if radix.is_none() => {
                    radix = Some(8);
                    s = after;
                }
                'd' if radix.is_none() => {
                    radix = Some(10);
                    s = after;
                }
                'x' if radix.is_none() => {
                    radix = Some(16);
                    s = after;
                }
                _ => return None,
            }
        } else {
            break;
        }
    }
    let radix = radix.unwrap_or(default_radix);
    if s.is_empty() {
        return None;
    }

    // Polar complex: `<real>@<real>`
    if let Some((r_str, theta_str)) = s.split_once('@') {
        let r = parse_real(r_str, radix)?;
        let theta = parse_real(theta_str, radix)?;
        let rf = r.to_f64();
        let tf = theta.to_f64();
        let mut num =
            SchemeNum::Complex(Real::Inexact(rf * tf.cos()), Real::Inexact(rf * tf.sin()));
        if exactness == Some(true) {
            num = num.to_exact()?;
        }
        return Some(num);
    }

    // Rectangular complex ending with `i` or `I`
    if let Some(body) = s.strip_suffix('i').or_else(|| s.strip_suffix('I')) {
        let num = parse_complex_body(body, radix)?;
        return apply_exactness(num, exactness);
    }

    // Pure real
    let r = parse_real(s, radix)?;
    apply_exactness(SchemeNum::Real(r), exactness)
}

fn apply_exactness(num: SchemeNum, exactness: Option<bool>) -> Option<SchemeNum> {
    match exactness {
        Some(true) => num.to_exact(),
        Some(false) => Some(num.to_inexact()),
        None => Some(num),
    }
}

fn parse_complex_body(body: &str, radix: u32) -> Option<SchemeNum> {
    // Pure imaginary shortcuts: `+i`, `-i`, `+inf.0i`, `-inf.0i`, `+nan.0i`, `-nan.0i`
    if body == "+" {
        return Some(SchemeNum::Complex(Real::zero_exact(), Real::from_i64(1)));
    }
    if body == "-" {
        return Some(SchemeNum::Complex(Real::zero_exact(), Real::from_i64(-1)));
    }
    // Find the last `+` or `-` that is NOT preceded by an exponent marker (`e/s/f/d/l`)
    // and is NOT at index 0!
    let bytes = body.as_bytes();
    let mut split_at = None;
    for i in (1..bytes.len()).rev() {
        if bytes[i] == b'+' || bytes[i] == b'-' {
            let prev = bytes[i - 1].to_ascii_lowercase();
            let is_exp = radix == 10 && matches!(prev, b'e' | b's' | b'f' | b'd' | b'l');
            if !is_exp {
                split_at = Some(i);
                break;
            }
        }
    }
    if let Some(idx) = split_at {
        let re_str = &body[..idx];
        let im_str = &body[idx..];
        let re = parse_real(re_str, radix)?;
        let im = if im_str == "+" {
            Real::from_i64(1)
        } else if im_str == "-" {
            Real::from_i64(-1)
        } else {
            parse_real(im_str, radix)?
        };
        // If either part is inexact, R7RS propagates inexactness? Note: `(make-rectangular 1.0 2)` vs `1.0+2i`:
        // Keeping exactness per-component (or converting if both?) — R7RS allows `1.0+2i` -> `1.0+2.0i` or `1.0+2i`.
        let (re, im) = if re.is_inexact() && !im.is_exact_zero() && im.is_exact() {
            (re, im.to_inexact())
        } else if im.is_inexact() && re.is_exact() {
            (re.to_inexact(), im)
        } else {
            (re, im)
        };
        Some(SchemeNum::make_rectangular(re, im))
    } else {
        // Pure imaginary with explicit sign (R7RS requires leading `+` or `-` for pure imaginary like `+2i`, `-2i`, `+nan.0i`)
        if !body.starts_with('+') && !body.starts_with('-') {
            return None;
        }
        let im = parse_real(body, radix)?;
        let re = if im.is_inexact() {
            Real::Inexact(0.0)
        } else {
            Real::zero_exact()
        };
        Some(SchemeNum::make_rectangular(re, im))
    }
}

fn parse_real(s: &str, radix: u32) -> Option<Real> {
    if s.is_empty() {
        return None;
    }
    let lower = s.to_ascii_lowercase();
    if lower == "+inf.0" {
        return Some(Real::Inexact(f64::INFINITY));
    }
    if lower == "-inf.0" {
        return Some(Real::Inexact(f64::NEG_INFINITY));
    }
    if lower == "+nan.0" || lower == "-nan.0" {
        return Some(Real::Inexact(f64::NAN));
    }
    // Rational `p/q`
    if let Some((num_s, den_s)) = s.split_once('/') {
        if den_s.starts_with('+') || den_s.starts_with('-') {
            return None;
        }
        let num = BigInt::from_str_radix(num_s, radix)?;
        let den = BigInt::from_str_radix(den_s, radix)?;
        let rat = BigRat::new(num, den)?;
        return Some(Real::Exact(rat));
    }
    // Exact integer in `radix`
    if let Some(n) = BigInt::from_str_radix(s, radix) {
        return Some(Real::Exact(BigRat::from_int(n)));
    }
    // Decimal floating point (only base 10!)
    if radix == 10 {
        parse_decimal_f64(s).map(Real::Inexact)
    } else {
        None
    }
}

fn parse_decimal_f64(s: &str) -> Option<f64> {
    // Reject whitespace or Rust-only `inf`/`nan`/`NaN` tokens (R7RS requires `+inf.0`/`+nan.0`)
    if s.bytes().any(|b| b.is_ascii_whitespace()) {
        return None;
    }
    let body = s
        .strip_prefix('+')
        .or_else(|| s.strip_prefix('-'))
        .unwrap_or(s);
    if body.is_empty() || !body.bytes().any(|b| b.is_ascii_digit()) {
        return None;
    }
    // Normalize R7RS exponent markers `s`/`f`/`d`/`l` -> `e`
    let mut norm = String::with_capacity(s.len());
    let mut seen_exp = false;
    let mut seen_dot = false;
    for (i, ch) in s.chars().enumerate() {
        match ch {
            '+' | '-' if i == 0 => norm.push(ch),
            '0'..='9' => norm.push(ch),
            '.' if !seen_dot && !seen_exp => {
                seen_dot = true;
                norm.push('.');
            }
            'e' | 'E' | 's' | 'S' | 'f' | 'F' | 'd' | 'D' | 'l' | 'L' if !seen_exp => {
                seen_exp = true;
                norm.push('e');
            }
            '+' | '-' if seen_exp && norm.ends_with('e') => norm.push(ch),
            _ => return None,
        }
    }
    // Must contain at least `.` or `e` (plain ints already handled above)
    if !seen_dot && !seen_exp {
        return None;
    }
    norm.parse::<f64>().ok()
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn bigint_edge_cases_and_ops() {
        assert_eq!(BigInt::zero().to_i64(), Some(0));
        assert_eq!(BigInt::zero().to_f64(), 0.0);
        assert_eq!(BigInt::zero().bit_len(), 0);
        assert_eq!(BigInt::zero().negate(), BigInt::zero());
        assert_eq!(BigInt::from_i64(i64::MIN).to_i64(), Some(i64::MIN));
        let too_big = BigInt::one().shl_bits(63);
        assert_eq!(too_big.to_i64(), None);
        assert_eq!(too_big.negate().to_i64(), Some(i64::MIN));
        assert_eq!(too_big.add(&BigInt::one()).negate().to_i64(), None);
        let huge = BigInt::one().shl_bits(96);
        assert_eq!(huge.to_i64(), None);

        // Carry propagation in add_mag, shl/shr word shifts, mul_u32
        let max_u32 = BigInt::from_u64(u64::from(u32::MAX));
        assert_eq!(max_u32.add(&BigInt::one()).to_i64(), Some(1i64 << 32));
        assert_eq!(BigInt::zero().shl_bits(10), BigInt::zero());
        assert_eq!(BigInt::zero().shr_bits(10), BigInt::zero());
        assert_eq!(BigInt::from_i64(5).shr_bits(64), BigInt::zero());
        assert_eq!(
            BigInt::from_i64(1).shl_bits(64).shr_bits(32).to_i64(),
            Some(1i64 << 32)
        );
        assert_eq!(BigInt::zero().mul_u32(7), BigInt::zero());
        assert_eq!(max_u32.mul_u32(2).to_i64(), Some(2 * i64::from(u32::MAX)));
        let mut m = BigInt::from_u64(u64::from(u32::MAX));
        m.add_u32_mag(0);
        m.add_u32_mag(1);
        assert_eq!(m.to_i64(), Some(1i64 << 32));

        // div_rem, isqrt, from_str_radix, to_str_radix
        assert!(BigInt::from_i64(5).div_rem(&BigInt::zero()).is_none());
        assert_eq!(
            BigInt::from_i64(5).div_rem(&BigInt::from_i64(-5)),
            Some((BigInt::from_i64(-1), BigInt::zero()))
        );
        assert!(BigInt::from_i64(-1).isqrt().is_none());
        assert_eq!(
            BigInt::zero().isqrt(),
            Some((BigInt::zero(), BigInt::zero()))
        );
        assert!(BigInt::from_str_radix("", 10).is_none());
        assert!(BigInt::from_str_radix("10", 1).is_none());
        assert!(BigInt::from_str_radix("+", 10).is_none());
        assert_eq!(
            BigInt::from_str_radix("+42", 10).unwrap().to_i64(),
            Some(42)
        );
        assert_eq!(BigInt::from_i64(-255).to_str_radix(16), "-ff");
        assert_eq!(BigInt::zero().to_str_radix(10), "0");
        assert_eq!(format!("{}", BigInt::from_i64(-99)), "-99");
    }

    #[test]
    fn bigrat_real_complex_and_parser_edge_cases() {
        assert!(BigRat::new(BigInt::one(), BigInt::zero()).is_none());
        assert_eq!(
            BigRat::new(BigInt::zero(), BigInt::from_i64(5)).unwrap(),
            BigRat::from_i64(0)
        );
        assert_eq!(
            BigRat::new(BigInt::from_i64(2), BigInt::from_i64(-4))
                .unwrap()
                .to_string(),
            "-1/2"
        );
        assert!(BigRat::from_f64_exact(f64::NAN).is_none());
        assert!(BigRat::from_f64_exact(f64::INFINITY).is_none());
        // Subnormal f64 exact conversion!
        let sub = BigRat::from_f64_exact(f64::from_bits(1)).unwrap();
        assert!(sub.is_pos());
        assert!(!sub.is_neg());
        // Huge numerator/denominator `to_f64` with negative shift
        let tiny_rat = BigRat::new(BigInt::one(), BigInt::one().shl_bits(100)).unwrap();
        assert!(tiny_rat.to_f64() > 0.0);
        let huge_rat = BigRat::new(BigInt::one().shl_bits(100), BigInt::from_i64(3)).unwrap();
        assert!(huge_rat.to_f64() > 1e29);
        assert_eq!(BigRat::from_i64(0).to_f64(), 0.0);

        // Rounding & rationalize
        let r_third = BigRat::new(BigInt::one(), BigInt::from_i64(3)).unwrap();
        assert_eq!(r_third.truncate(), BigInt::zero());
        assert_eq!(r_third.round(), BigInt::zero());
        let r_half = BigRat::new(BigInt::one(), BigInt::from_i64(2)).unwrap();
        assert_eq!(r_half.round(), BigInt::zero()); // tie to even!
        let r_neg_3half = BigRat::new(BigInt::from_i64(-3), BigInt::from_i64(2)).unwrap();
        assert_eq!(r_neg_3half.round(), BigInt::from_i64(-2));
        let r_neg_4third = BigRat::new(BigInt::from_i64(-4), BigInt::from_i64(3)).unwrap();
        assert_eq!(r_neg_4third.floor(), BigInt::from_i64(-2));
        assert_eq!(r_neg_4third.ceiling(), BigInt::from_i64(-1));
        assert_eq!(
            r_third.rationalize(&BigRat::from_i64(1)),
            BigRat::from_i64(0)
        );
        assert_eq!(
            r_third
                .negate()
                .rationalize(&BigRat::new(BigInt::one(), BigInt::from_i64(10)).unwrap()),
            r_third.negate()
        );
        let r_exact_int = BigRat::from_i64(5);
        assert_eq!(r_exact_int.rationalize(&BigRat::from_i64(0)), r_exact_int);
        assert!(r_third.partial_cmp(&r_half) == Some(Ordering::Less));
        assert!(r_third.div(&BigRat::from_i64(0)).is_none());
        assert!(BigRat::from_i64(0).pow_int(&BigInt::from_i64(-1)).is_none());
        assert!(
            BigRat::from_i64(2)
                .pow_int(&BigInt::from_i64(200_000))
                .is_none()
        );

        // Real & Complex ops, polar notation, invalid literals
        let c1 = parse_number("1+2i", 10).unwrap();
        let c2 = parse_number("3-4i", 10).unwrap();
        assert_eq!(c1.add(&c2).to_string(), "4-2i");
        assert_eq!(c1.sub(&c2).to_string(), "-2+6i");
        assert_eq!(c1.mul(&c2).to_string(), "11+2i");
        assert!(c1.div(&c2).is_some());
        assert!(c1.div(&SchemeNum::from_i64(0)).is_none());
        assert!(!c1.is_real());
        assert!(!c1.is_rational());
        assert!(!c1.is_integer());
        assert!(c1.is_exact());
        assert!(!c1.is_zero());
        assert!(c1.to_exact().is_some());
        assert!(c1.to_inexact().is_inexact());
        assert!(c1.sqrt().is_inexact());
        assert!(parse_number("1@0", 10).unwrap().is_inexact());
        assert!(parse_number("#e1@0", 10).unwrap().is_exact());
        assert!(parse_number("-nan.0", 10).unwrap().is_nan());
        assert!(parse_number("1+i", 10).is_some());
        assert!(parse_number("1-i", 10).is_some());
        assert!(parse_number("", 10).is_none());
        assert!(parse_number("#e#e1", 10).is_none());
        assert!(parse_number("#b#x1", 10).is_none());
        assert!(parse_number("#z1", 10).is_none());
        assert!(parse_number("#e", 10).is_none());
        assert!(parse_number("2i", 10).is_none());
        assert!(parse_number("1/-2", 10).is_none());
        assert!(parse_number("#b1.5", 10).is_none());
        assert!(parse_number("+", 10).is_none());
        assert!(parse_number("1 2", 10).is_none());
        assert!(parse_number("1.2.3", 10).is_none());
        assert!(parse_number("1e+2", 10).is_some());
        assert!(
            Real::Inexact(f64::INFINITY).cmp_real(&Real::from_i64(5)) == Some(Ordering::Greater)
        );
        assert!(
            Real::Inexact(f64::NEG_INFINITY).cmp_real(&Real::from_i64(5)) == Some(Ordering::Less)
        );
        assert!(Real::from_i64(5).cmp_real(&Real::Inexact(f64::INFINITY)) == Some(Ordering::Less));
        assert!(
            Real::from_i64(5).cmp_real(&Real::Inexact(f64::NEG_INFINITY))
                == Some(Ordering::Greater)
        );
        assert!(Real::Inexact(f64::NAN).eqv(&Real::Inexact(f64::NAN)));
        assert!(!Real::from_i64(1).eqv(&Real::Inexact(1.0)));
        assert_eq!(format_f64_r7rs(-0.0), "-0.0");
    }
}
