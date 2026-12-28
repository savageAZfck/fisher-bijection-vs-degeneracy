// dyadic.rs - exact signed dyadic interval arithmetic for the Fisher experiment.
//
// Pure Rust, no external crates.  Values are arbitrary-precision integers
// with an explicit power-of-two exponent.  Every interval operation rounds
// outward to a 120-bit significand, so no bottom-tier Tier 3 entry can
// collapse to a floating-point zero regardless of depth.

#![allow(dead_code)]

use std::cmp::Ordering;

pub const PREC: u32 = 120;

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum Round {
    Down, // toward -infinity
    Up,   // toward +infinity
}

#[derive(Clone, Debug, Eq, PartialEq)]
pub struct Big {
    neg: bool,
    limbs: Vec<u32>, // little-endian, no trailing zero limbs
}

impl Big {
    pub fn zero() -> Big {
        Big { neg: false, limbs: Vec::new() }
    }
    pub fn one() -> Big {
        Big { neg: false, limbs: vec![1] }
    }
    fn from_u64(v: u64) -> Big {
        if v == 0 {
            return Big::zero();
        }
        let mut limbs = vec![v as u32];
        if (v >> 32) != 0 {
            limbs.push((v >> 32) as u32);
        }
        Big { neg: false, limbs }
    }
    pub fn from_i128(v: i128) -> Big {
        if v == 0 {
            return Big::zero();
        }
        let neg = v < 0;
        let mag: u128 = if neg { (-(v + 1)) as u128 + 1 } else { v as u128 };
        let lo = mag as u64;
        let hi = (mag >> 64) as u64;
        let mut limbs = Vec::new();
        limbs.push(lo as u32);
        limbs.push((lo >> 32) as u32);
        if hi != 0 {
            limbs.push(hi as u32);
            limbs.push((hi >> 32) as u32);
        }
        let mut b = Big { neg, limbs };
        b.norm();
        b
    }
    fn norm(&mut self) {
        while self.limbs.last() == Some(&0) {
            self.limbs.pop();
        }
        if self.limbs.is_empty() {
            self.neg = false;
        }
    }
    pub fn is_zero(&self) -> bool {
        self.limbs.is_empty()
    }
    pub fn is_neg(&self) -> bool {
        self.neg && !self.is_zero()
    }
    pub fn signum(&self) -> i32 {
        if self.is_zero() { 0 } else if self.neg { -1 } else { 1 }
    }
    pub fn bit_len(&self) -> u32 {
        match self.limbs.last() {
            None => 0,
            Some(&top) => (self.limbs.len() as u32 - 1) * 32 + (32 - top.leading_zeros()),
        }
    }
    pub fn get_bit(&self, i: u32) -> bool {
        let limb = (i / 32) as usize;
        if limb >= self.limbs.len() {
            false
        } else {
            ((self.limbs[limb] >> (i % 32)) & 1) != 0
        }
    }
    fn set_bit(&mut self, i: u32) {
        let limb = (i / 32) as usize;
        if limb >= self.limbs.len() {
            self.limbs.resize(limb + 1, 0);
        }
        self.limbs[limb] |= 1u32 << (i % 32);
    }
    fn cmp_abs(&self, other: &Big) -> Ordering {
        if self.limbs.len() != other.limbs.len() {
            return self.limbs.len().cmp(&other.limbs.len());
        }
        for i in (0..self.limbs.len()).rev() {
            let o = self.limbs[i].cmp(&other.limbs[i]);
            if o != Ordering::Equal {
                return o;
            }
        }
        Ordering::Equal
    }
    pub fn cmp_signed(&self, other: &Big) -> Ordering {
        if self.neg != other.neg {
            if self.is_zero() && other.is_zero() {
                return Ordering::Equal;
            }
            return if self.neg { Ordering::Less } else { Ordering::Greater };
        }
        let a = self.cmp_abs(other);
        if self.neg { a.reverse() } else { a }
    }
    fn add_abs(a: &Big, b: &Big) -> Big {
        let n = a.limbs.len().max(b.limbs.len());
        let mut out = Vec::with_capacity(n + 1);
        let mut carry = 0u64;
        for i in 0..n {
            let av = *a.limbs.get(i).unwrap_or(&0) as u64;
            let bv = *b.limbs.get(i).unwrap_or(&0) as u64;
            let s = av + bv + carry;
            out.push((s & 0xffff_ffff) as u32);
            carry = s >> 32;
        }
        if carry != 0 {
            out.push(carry as u32);
        }
        let mut r = Big { neg: false, limbs: out };
        r.norm();
        r
    }
    // requires |a| >= |b|
    fn sub_abs(a: &Big, b: &Big) -> Big {
        let mut out = Vec::with_capacity(a.limbs.len());
        let mut borrow = 0i64;
        for i in 0..a.limbs.len() {
            let av = a.limbs[i] as i64;
            let bv = *b.limbs.get(i).unwrap_or(&0) as i64;
            let mut d = av - bv - borrow;
            if d < 0 {
                d += 1i64 << 32;
                borrow = 1;
            } else {
                borrow = 0;
            }
            out.push(d as u32);
        }
        let mut r = Big { neg: false, limbs: out };
        r.norm();
        r
    }
    pub fn add(&self, other: &Big) -> Big {
        if self.neg == other.neg {
            let mut r = Big::add_abs(self, other);
            r.neg = self.neg;
            r.norm();
            r
        } else {
            let c = self.cmp_abs(other);
            match c {
                Ordering::Equal => Big::zero(),
                Ordering::Greater => {
                    let mut r = Big::sub_abs(self, other);
                    r.neg = self.neg;
                    r.norm();
                    r
                }
                Ordering::Less => {
                    let mut r = Big::sub_abs(other, self);
                    r.neg = other.neg;
                    r.norm();
                    r
                }
            }
        }
    }
    pub fn sub(&self, other: &Big) -> Big {
        let mut n = other.clone();
        if !n.is_zero() {
            n.neg = !n.neg;
        }
        self.add(&n)
    }
    pub fn neg(&self) -> Big {
        let mut r = self.clone();
        if !r.is_zero() {
            r.neg = !r.neg;
        }
        r
    }
    pub fn mul(&self, other: &Big) -> Big {
        if self.is_zero() || other.is_zero() {
            return Big::zero();
        }
        let mut out = vec![0u32; self.limbs.len() + other.limbs.len()];
        for i in 0..self.limbs.len() {
            let mut carry = 0u64;
            for j in 0..other.limbs.len() {
                let idx = i + j;
                let cur = out[idx] as u64
                    + (self.limbs[i] as u64) * (other.limbs[j] as u64)
                    + carry;
                out[idx] = (cur & 0xffff_ffff) as u32;
                carry = cur >> 32;
            }
            let mut k = i + other.limbs.len();
            while carry != 0 {
                if k >= out.len() {
                    out.push(0);
                }
                let cur = out[k] as u64 + carry;
                out[k] = (cur & 0xffff_ffff) as u32;
                carry = cur >> 32;
                k += 1;
            }
        }
        let mut r = Big { neg: self.neg ^ other.neg, limbs: out };
        r.norm();
        r
    }
    pub fn mul_u32(&self, m: u32) -> Big {
        if m == 0 || self.is_zero() {
            return Big::zero();
        }
        let mut out = Vec::with_capacity(self.limbs.len() + 1);
        let mut carry = 0u64;
        for &limb in &self.limbs {
            let cur = (limb as u64) * (m as u64) + carry;
            out.push((cur & 0xffff_ffff) as u32);
            carry = cur >> 32;
        }
        if carry != 0 {
            out.push(carry as u32);
        }
        let mut r = Big { neg: self.neg, limbs: out };
        r.norm();
        r
    }
    pub fn shl(&self, bits: u32) -> Big {
        if self.is_zero() || bits == 0 {
            return self.clone();
        }
        let limb_shift = (bits / 32) as usize;
        let bit_shift = bits % 32;
        let mut out = vec![0u32; limb_shift + self.limbs.len() + 1];
        if bit_shift == 0 {
            for (i, &v) in self.limbs.iter().enumerate() {
                out[i + limb_shift] = v;
            }
        } else {
            let mut carry = 0u32;
            for (i, &v) in self.limbs.iter().enumerate() {
                out[i + limb_shift] = (v << bit_shift) | carry;
                carry = v >> (32 - bit_shift);
            }
            if carry != 0 {
                out[limb_shift + self.limbs.len()] = carry;
            }
        }
        let mut r = Big { neg: self.neg, limbs: out };
        r.norm();
        r
    }
    // absolute value shifted right by bits, plus remainder flag (any low bit set)
    fn shr_abs_with_rem(&self, bits: u32) -> (Big, bool) {
        if bits == 0 {
            return (Big { neg: false, limbs: self.limbs.clone() }, false);
        }
        let limb_shift = (bits / 32) as usize;
        let bit_shift = bits % 32;
        if limb_shift >= self.limbs.len() {
            let rem = !self.is_zero();
            return (Big::zero(), rem);
        }
        let mut rem = false;
        if bit_shift == 0 {
            for i in 0..limb_shift {
                if self.limbs[i] != 0 {
                    rem = true;
                    break;
                }
            }
            let mut out = self.limbs[limb_shift..].to_vec();
            let mut r = Big { neg: false, limbs: out.split_off(0) };
            r.norm();
            return (r, rem);
        }
        for i in 0..limb_shift {
            if self.limbs[i] != 0 {
                rem = true;
            }
        }
        if (self.limbs[limb_shift] & ((1u32 << bit_shift) - 1)) != 0 {
            rem = true;
        }
        let mut out = Vec::with_capacity(self.limbs.len() - limb_shift);
        for i in limb_shift..self.limbs.len() {
            let lo = self.limbs[i] >> bit_shift;
            let hi = if i + 1 < self.limbs.len() {
                self.limbs[i + 1] << (32 - bit_shift)
            } else {
                0
            };
            out.push(lo | hi);
        }
        let mut r = Big { neg: false, limbs: out };
        r.norm();
        (r, rem)
    }
    pub fn shr(&self, bits: u32) -> Big {
        let (m, _) = self.shr_abs_with_rem(bits);
        let mut r = m;
        r.neg = self.neg;
        r.norm();
        r
    }
    // unsigned divmod for absolute values
    pub fn divmod_abs(a: &Big, b: &Big) -> (Big, Big) {
        assert!(!b.is_zero(), "Big division by zero");
        let a = Big { neg: false, limbs: a.limbs.clone() };
        let b = Big { neg: false, limbs: b.limbs.clone() };
        if a.cmp_abs(&b) == Ordering::Less {
            return (Big::zero(), a);
        }
        let n = a.bit_len();
        let mut q = Big::zero();
        let mut r = Big::zero();
        for i in (0..n).rev() {
            r = r.shl(1);
            if a.get_bit(i) {
                if r.limbs.is_empty() {
                    r.limbs.push(1);
                } else {
                    r.limbs[0] |= 1;
                }
            }
            if r.cmp_abs(&b) != Ordering::Less {
                r = Big::sub_abs(&r, &b);
                q.set_bit(i);
            }
        }
        q.norm();
        r.norm();
        (q, r)
    }
    fn pow_u32(&self, mut k: u32) -> Big {
        let mut result = Big::one();
        let mut base = self.clone();
        while k > 0 {
            if k & 1 == 1 {
                result = result.mul(&base);
            }
            k >>= 1;
            if k > 0 {
                base = base.mul(&base);
            }
        }
        result
    }
    // Floor of the k-th root of a nonnegative Big, exact integer arithmetic.
    fn nth_root_floor(&self, k: u32) -> Big {
        assert!(k > 0, "nth root order must be positive");
        assert!(!self.neg, "nth root of negative Big");
        if self.is_zero() {
            return Big::zero();
        }
        let bl = self.bit_len();
        let root_bits = (bl + k - 1) / k;
        let one = Big::one();
        let mut lo = Big::zero();
        let mut hi = one.shl(root_bits + 1);
        while lo.add(&one).cmp_signed(&hi) == Ordering::Less {
            let mid = lo.add(&hi).shr(1);
            if mid.pow_u32(k).cmp_signed(self) != Ordering::Greater {
                lo = mid;
            } else {
                hi = mid;
            }
        }
        lo
    }
    pub fn divmod_u32_abs(&self, d: u32) -> (Big, u32) {
        assert!(d != 0);
        let mut q = vec![0u32; self.limbs.len()];
        let mut rem = 0u64;
        for i in (0..self.limbs.len()).rev() {
            let cur = (rem << 32) | self.limbs[i] as u64;
            q[i] = (cur / d as u64) as u32;
            rem = cur % d as u64;
        }
        let mut r = Big { neg: false, limbs: q };
        r.norm();
        (r, rem as u32)
    }
    pub fn to_f64(&self) -> f64 {
        let mut x = 0.0f64;
        for &limb in self.limbs.iter().rev() {
            x = x * 4294967296.0 + limb as f64;
        }
        if self.neg { -x } else { x }
    }
}

#[derive(Clone, Debug)]
pub struct Dyadic {
    pub m: Big,
    pub exp: i32,
}

impl Dyadic {
    pub fn zero() -> Dyadic {
        Dyadic { m: Big::zero(), exp: 0 }
    }
    pub fn one() -> Dyadic {
        Dyadic { m: Big::one(), exp: 0 }
    }
    pub fn from_i128(v: i128) -> Dyadic {
        Dyadic { m: Big::from_i128(v), exp: 0 }
    }
    pub fn from_big(m: Big, exp: i32) -> Dyadic {
        if m.is_zero() {
            Dyadic::zero()
        } else {
            Dyadic { m, exp }
        }
    }
    pub fn is_zero(&self) -> bool {
        self.m.is_zero()
    }
    pub fn is_neg(&self) -> bool {
        self.m.is_neg()
    }
    pub fn signum(&self) -> i32 {
        self.m.signum()
    }
    fn align(&self, other: &Dyadic) -> (Big, Big, i32) {
        if self.m.is_zero() && other.m.is_zero() {
            return (Big::zero(), Big::zero(), 0);
        }
        let e = self.exp.min(other.exp);
        let a = self.m.shl((self.exp - e) as u32);
        let b = other.m.shl((other.exp - e) as u32);
        (a, b, e)
    }
    pub fn cmp_val(&self, other: &Dyadic) -> Ordering {
        let (a, b, _) = self.align(other);
        a.cmp_signed(&b)
    }
    pub fn add_exact(&self, other: &Dyadic) -> Dyadic {
        let (a, b, e) = self.align(other);
        let m = a.add(&b);
        if m.is_zero() { Dyadic::zero() } else { Dyadic { m, exp: e } }
    }
    pub fn sub_exact(&self, other: &Dyadic) -> Dyadic {
        let (a, b, e) = self.align(other);
        let m = a.sub(&b);
        if m.is_zero() { Dyadic::zero() } else { Dyadic { m, exp: e } }
    }
    pub fn mul_exact(&self, other: &Dyadic) -> Dyadic {
        if self.is_zero() || other.is_zero() {
            return Dyadic::zero();
        }
        Dyadic { m: self.m.mul(&other.m), exp: self.exp + other.exp }
    }
    pub fn round(&self, r: Round) -> Dyadic {
        let bits = self.m.bit_len();
        if bits <= PREC {
            return self.clone();
        }
        let shift = bits - PREC;
        let (q, rem) = self.m.shr_abs_with_rem(shift);
        let q_plus = if rem { q.add(&Big::one()) } else { q.clone() };
        let new_exp = self.exp + shift as i32;
        let out_m = match (self.m.is_neg(), r) {
            (false, Round::Down) => q,
            (false, Round::Up) => q_plus,
            (true, Round::Down) => q_plus.neg(),
            (true, Round::Up) => q.neg(),
        };
        if out_m.is_zero() {
            Dyadic::zero()
        } else {
            Dyadic { m: out_m, exp: new_exp }
        }
    }
    // exact quotient rounded to PREC significant bits in direction r
    pub fn div_by(&self, other: &Dyadic, r: Round) -> Dyadic {
        assert!(!other.is_zero(), "Dyadic division by zero");
        if self.is_zero() {
            return Dyadic::zero();
        }
        let a_neg = self.m.is_neg();
        let b_neg = other.m.is_neg();
        let neg = a_neg ^ b_neg;
        let a = Big { neg: false, limbs: self.m.limbs.clone() };
        let b = Big { neg: false, limbs: other.m.limbs.clone() };
        let alen = a.bit_len() as i32;
        let blen = b.bit_len() as i32;
        let need = PREC as i32 + 4 + (blen - alen).max(0);
        let k = need.max(0) as u32;
        let num = a.shl(k);
        let (q, rem) = Big::divmod_abs(&num, &b);
        let q_plus = if !rem.is_zero() { q.add(&Big::one()) } else { q.clone() };
        let out_abs = match (neg, r) {
            (false, Round::Down) => q,
            (false, Round::Up) => q_plus,
            (true, Round::Down) => q_plus,
            (true, Round::Up) => q,
        };
        let mut d = Dyadic {
            m: if neg { out_abs.neg() } else { out_abs },
            exp: self.exp - other.exp - k as i32,
        };
        if d.m.is_zero() {
            return Dyadic::zero();
        }
        d = d.round(r);
        d
    }
    pub fn div_by_u32(&self, c: u32, r: Round) -> Dyadic {
        assert!(c != 0);
        if self.is_zero() {
            return Dyadic::zero();
        }
        let neg = self.m.is_neg();
        let a = Big { neg: false, limbs: self.m.limbs.clone() };
        // Keep enough quotient bits before outward rounding.
        let k = PREC;
        let num = a.shl(k);
        let (q, rem) = num.divmod_u32_abs(c);
        let q_plus = if rem != 0 { q.add(&Big::one()) } else { q.clone() };
        let out_abs = match (neg, r) {
            (false, Round::Down) => q,
            (false, Round::Up) => q_plus,
            (true, Round::Down) => q_plus,
            (true, Round::Up) => q,
        };
        let mut d = Dyadic {
            m: if neg { out_abs.neg() } else { out_abs },
            exp: self.exp - k as i32,
        };
        if d.m.is_zero() {
            return Dyadic::zero();
        }
        d = d.round(r);
        d
    }
    pub fn to_f64(&self) -> f64 {
        let mut v = self.m.to_f64();
        if v == 0.0 {
            return 0.0;
        }
        v *= 2.0f64.powi(self.exp);
        v
    }
    // decimal scientific string with 17 significant digits, rounded toward -inf/+inf
    pub fn to_sci(&self, r: Round) -> String {
        if self.is_zero() {
            return "0".to_string();
        }
        let neg = self.m.is_neg();
        let abs_m = Big { neg: false, limbs: self.m.limbs.clone() };
        let bl = abs_m.bit_len() as i32;
        // initial estimate of floor(log10(|value|))
        let mut e10 = (((bl as f64) + (self.exp as f64) - 1.0) * 0.3010299956639812).floor() as i32;
        let pow10 = |n: i32| -> Big {
            let mut p = Big::one();
            for _ in 0..n {
                p = p.mul_u32(10);
            }
            p
        };
        // compare |value| with 10^e10 exactly
        // robust adjustment using rational compare via scaling to common denominator
        let cmp_ge = |e: i32| -> bool {
            let p = pow10(e.abs());
            if e >= 0 {
                // abs_m * 2^exp >= 10^e
                if self.exp >= 0 {
                    abs_m.shl(self.exp as u32).cmp_signed(&p) != Ordering::Less
                } else {
                    abs_m.cmp_signed(&p.shl((-self.exp) as u32)) != Ordering::Less
                }
            } else {
                // abs_m * 2^exp >= 10^e = 1/10^|e|
                // multiply both sides by 10^|e| (and 2^-exp if negative handled by scaling)
                let lhs = abs_m.mul(&p);
                if self.exp >= 0 {
                    lhs.shl(self.exp as u32).cmp_signed(&Big::one()) != Ordering::Less
                } else {
                    lhs.cmp_signed(&Big::one().shl((-self.exp) as u32)) != Ordering::Less
                }
            }
        };
        while !cmp_ge(e10) {
            e10 -= 1;
        }
        while cmp_ge(e10 + 1) {
            e10 += 1;
        }
        let d: i32 = 17; // significant digits
        let p = d - 1 - e10; // scale by 10^p
        // scaled = |value| * 10^p = (abs_m * 2^exp * 10^p)
        let mut num = abs_m.clone();
        let mut den = Big::one();
        if self.exp >= 0 {
            num = num.shl(self.exp as u32);
        } else {
            den = den.shl((-self.exp) as u32);
        }
        if p >= 0 {
            num = num.mul(&pow10(p));
        } else {
            den = den.mul(&pow10(-p));
        }
        let (q, rem) = Big::divmod_abs(&num, &den);
        let ceil_abs = match (neg, r) {
            (false, Round::Up) => !rem.is_zero(),
            (true, Round::Down) => !rem.is_zero(),
            _ => false,
        };
        let mut digits: Vec<u32> = Vec::new();
        // ensure q has d digits
        let mut tmp = q.clone();
        if tmp.is_zero() {
            digits.push(0);
        } else {
            while !tmp.is_zero() {
                let (q2, r2) = tmp.divmod_u32_abs(10);
                digits.push(r2);
                tmp = q2;
            }
        }
        while digits.len() < d as usize {
            digits.push(0);
        }
        // least-significant first; increment if outward ceil
        if ceil_abs {
            let mut carry = 1u32;
            for x in digits.iter_mut() {
                let s = *x + carry;
                *x = s % 10;
                carry = s / 10;
                if carry == 0 {
                    break;
                }
            }
            if carry != 0 {
                digits.push(carry);
            }
        }
        // If rounding produced d+1 digits, adjust exponent and drop one
        if digits.len() > d as usize {
            e10 += 1;
            digits.truncate(d as usize);
        }
        while digits.len() < d as usize {
            digits.push(0);
        }
        let mut s = String::new();
        if neg && !(digits.iter().all(|&x| x == 0)) {
            s.push('-');
        }
        s.push(char::from_digit(digits[d as usize - 1], 10).unwrap());
        s.push('.');
        for i in (0..(d as usize - 1)).rev() {
            s.push(char::from_digit(digits[i], 10).unwrap());
        }
        s.push('e');
        s.push_str(&e10.to_string());
        s
    }
}

#[derive(Clone, Debug)]
pub struct Iv {
    pub lo: Dyadic,
    pub hi: Dyadic,
}

impl Iv {
    pub fn point(x: Dyadic) -> Iv {
        Iv { lo: x.clone(), hi: x }
    }
    pub fn from_i128(v: i128) -> Iv {
        Iv::point(Dyadic::from_i128(v))
    }
    pub fn new(lo: Dyadic, hi: Dyadic) -> Iv {
        assert!(lo.cmp_val(&hi) != Ordering::Greater, "invalid interval");
        Iv { lo, hi }
    }
    pub fn zero() -> Iv {
        Iv::from_i128(0)
    }
    pub fn one() -> Iv {
        Iv::from_i128(1)
    }
    pub fn is_nonnegative(&self) -> bool {
        self.lo.signum() >= 0
    }
    pub fn is_strictly_positive(&self) -> bool {
        self.lo.signum() > 0
    }
    pub fn add(&self, other: &Iv) -> Iv {
        let lo = self.lo.add_exact(&other.lo).round(Round::Down);
        let hi = self.hi.add_exact(&other.hi).round(Round::Up);
        Iv::new(lo, hi)
    }
    pub fn sub(&self, other: &Iv) -> Iv {
        let lo = self.lo.sub_exact(&other.hi).round(Round::Down);
        let hi = self.hi.sub_exact(&other.lo).round(Round::Up);
        Iv::new(lo, hi)
    }
    pub fn mul(&self, other: &Iv) -> Iv {
        let corners = [
            self.lo.mul_exact(&other.lo),
            self.lo.mul_exact(&other.hi),
            self.hi.mul_exact(&other.lo),
            self.hi.mul_exact(&other.hi),
        ];
        let mut minv = corners[0].clone();
        let mut maxv = corners[0].clone();
        for c in corners.iter().skip(1) {
            if c.cmp_val(&minv) == Ordering::Less {
                minv = c.clone();
            }
            if c.cmp_val(&maxv) == Ordering::Greater {
                maxv = c.clone();
            }
        }
        Iv::new(minv.round(Round::Down), maxv.round(Round::Up))
    }
    pub fn square(&self) -> Iv {
        if self.lo.signum() <= 0 && self.hi.signum() >= 0 {
            let a = self.lo.mul_exact(&self.lo);
            let b = self.hi.mul_exact(&self.hi);
            let mx = if a.cmp_val(&b) == Ordering::Greater { a } else { b };
            Iv::new(Dyadic::zero(), mx.round(Round::Up))
        } else {
            self.mul(self)
        }
    }
    pub fn div_pos(&self, other: &Iv) -> Iv {
        assert!(other.lo.signum() > 0, "interval division by non-positive denominator");
        // Evaluate all four endpoint quotients so a numerator interval that
        // straddles zero is enclosed correctly.
        let mut lo: Option<Dyadic> = None;
        let mut hi: Option<Dyadic> = None;
        for (num, den) in [
            (&self.lo, &other.lo),
            (&self.lo, &other.hi),
            (&self.hi, &other.lo),
            (&self.hi, &other.hi),
        ] {
            let qd = num.div_by(den, Round::Down);
            let qu = num.div_by(den, Round::Up);
            if lo.as_ref().map(|x| qd.cmp_val(x) == Ordering::Less).unwrap_or(true) {
                lo = Some(qd);
            }
            if hi.as_ref().map(|x| qu.cmp_val(x) == Ordering::Greater).unwrap_or(true) {
                hi = Some(qu);
            }
        }
        Iv::new(lo.unwrap(), hi.unwrap())
    }
    pub fn div_small(&self, c: u32) -> Iv {
        let lo = self.lo.div_by_u32(c, Round::Down);
        let hi = self.hi.div_by_u32(c, Round::Up);
        Iv::new(lo, hi)
    }
    pub fn mul_small(&self, c: u32) -> Iv {
        self.mul(&Iv::from_i128(c as i128))
    }
    pub fn cmp_const(&self, v: i128) -> Ordering {
        let c = Dyadic::from_i128(v);
        if self.hi.cmp_val(&c) == Ordering::Less {
            Ordering::Less
        } else if self.lo.cmp_val(&c) == Ordering::Greater {
            Ordering::Greater
        } else {
            Ordering::Equal
        }
    }
    pub fn clamp_zero_to_one(&self) -> Iv {
        let zero = dyadic_iv_zero();
        let one = dyadic_iv_one();
        let lo = if self.lo.cmp_val(&zero) == Ordering::Less { zero.clone() } else { self.lo.clone() };
        let hi = if self.hi.cmp_val(&one) == Ordering::Greater { one } else { self.hi.clone() };
        if lo.cmp_val(&hi) == Ordering::Greater { Iv::new(self.lo.clone(), self.lo.clone()) } else { Iv::new(lo, hi) }
    }
    pub fn to_json_fields(&self) -> String {
        format!("{{\"lo\":\"{}\",\"hi\":\"{}\",\"lo_f64\":{},\"hi_f64\":{}}}",
            self.lo.to_sci(Round::Down),
            self.hi.to_sci(Round::Up),
            fmt_f64(self.lo.to_f64()),
            fmt_f64(self.hi.to_f64()))
    }
}

fn dyadic_iv_zero() -> Dyadic {
    Dyadic::zero()
}
fn dyadic_iv_one() -> Dyadic {
    Dyadic::one()
}

pub fn fmt_f64(x: f64) -> String {
    if !x.is_finite() {
        return "null".to_string();
    }
    let s = format!("{:.12e}", x);
    // keep valid JSON number
    s
}

// ln(2) interval computed once by the atanh series ln2 = 2 sum_{k>=0} (1/3)^(2k+1)/(2k+1)
pub fn ln2_interval() -> Iv {
    let z = Iv::new(
        Dyadic::one().div_by(&Dyadic::from_i128(3), Round::Down),
        Dyadic::one().div_by(&Dyadic::from_i128(3), Round::Up),
    );
    ln_from_z(&z)
}

fn ln_from_z(z: &Iv) -> Iv {
    // ln relation uses 2*atanh(z); caller supplies z = (x-1)/(x+1)
    let mut sum = z.clone();
    let z2 = z.mul(z);
    let mut term = z.clone();
    let terms: u32 = 72;
    for n in 1..=terms {
        term = term.mul(&z2);
        let denom = 2 * n + 1;
        let t = term.div_small(denom);
        // series terms are nonnegative for z>=0; keep outward accumulation
        sum = sum.add(&t);
    }
    let mut res = sum.mul_small(2);
    // conservative tail bound: 2 * z^(2*(terms+1)+1) / ((2*terms+3)*(1-z^2))
    // z <= 1/3 for all x in [1,2); use rational bound 2*(1/3)^(2*terms+3)/((2*terms+3)*(8/9))
    let mut tail = Iv::new(
        Dyadic::one().div_by(&Dyadic::from_i128(3), Round::Down),
        Dyadic::one().div_by(&Dyadic::from_i128(3), Round::Up),
    );
    let z2b = tail.mul(&tail);
    for _ in 0..(2 * terms + 3) {
        tail = tail.mul(&z2b);
    }
    tail = tail.mul_small(2);
    tail = tail.div_small(2 * terms + 3);
    // divide by (1 - 1/9) = 8/9 -> multiply by 9/8
    tail = tail.mul(&Iv::from_i128(9)).div_small(8);
    res = res.add(&tail);
    res
}

// Enclosure of ln(x) for exact positive dyadic x.
pub fn ln_point(x: &Dyadic) -> Iv {
    assert!(x.signum() > 0, "ln of non-positive");
    let bl = x.m.bit_len() as i32;
    let k = bl - 1 + x.exp;
    // m = x / 2^k in [1,2)
    let m = Dyadic::from_big(x.m.clone(), x.exp - k);
    let ln2 = ln2_interval();
    let k_iv = Iv::from_i128(k as i128).mul(&ln2);
    // z = (m - 1)/(m + 1), m in [1,2)
    let one = Dyadic::one();
    let num_lo = m.sub_exact(&one).round(Round::Down);
    let num_hi = m.sub_exact(&one).round(Round::Up);
    let den_lo = m.add_exact(&one).round(Round::Down);
    let den_hi = m.add_exact(&one).round(Round::Up);
    let z = Iv::new(
        num_lo.div_by(&den_hi, Round::Down),
        num_hi.div_by(&den_lo, Round::Up),
    );
    let ln_m = ln_from_z(&z);
    k_iv.add(&ln_m)
}

pub fn ln_interval(x: &Iv) -> Iv {
    assert!(x.lo.signum() > 0, "ln of interval touching non-positive");
    let a = ln_point(&x.lo);
    let b = ln_point(&x.hi);
    Iv::new(a.lo, b.hi)
}

// sqrt(n) enclosure for nonnegative integer n
pub fn sqrt_int(n: u64) -> Iv {
    if n == 0 {
        return Iv::zero();
    }
    let k: u32 = PREC / 2 + 2;
    let shifted = Big::from_i128(n as i128).shl(2 * k);
    // integer sqrt via Newton on Big
    let mut x = Big::one().shl(((shifted.bit_len() + 1) / 2).max(1));
    loop {
        // y = (x + n/x)/2
        let (q, _) = Big::divmod_abs(&shifted, &x);
        let y = x.add(&q).shr(1);
        if y.cmp_signed(&x) != Ordering::Less {
            break;
        }
        x = y;
    }
    // x^2 <= shifted < (x+1)^2
    let sq = x.mul(&x);
    let exact = sq.cmp_signed(&shifted) == Ordering::Equal;
    let lo = Dyadic::from_big(x.clone(), -(k as i32)).round(Round::Down);
    let hi = if exact {
        lo.clone()
    } else {
        Dyadic::from_big(x.add(&Big::one()), -(k as i32)).round(Round::Up)
    };
    Iv::new(lo, hi)
}

fn dyadic_nth_root_endpoint(d: &Dyadic, k: u32, up: bool) -> Dyadic {
    assert!(d.signum() > 0, "nth root of non-positive Dyadic");
    let need = if d.exp < 0 {
        (((-d.exp) as u32) + k - 1) / k
    } else {
        0
    };
    let kk = PREC + need + 8;
    let shift = d.exp as i64 + (k as i64) * (kk as i64);
    assert!(shift >= 0, "internal scaling error in nth root");
    let n = d.m.shl(shift as u32);
    let q = n.nth_root_floor(k);
    let q_final = if up && q.pow_u32(k).cmp_signed(&n) != Ordering::Equal {
        q.add(&Big::one())
    } else {
        q
    };
    let signed = if d.is_neg() { q_final.neg() } else { q_final };
    let r = if up { Round::Up } else { Round::Down };
    Dyadic::from_big(signed, -(kk as i32)).round(r)
}

// Outward-rounded k-th root of a strictly positive interval.
pub fn nth_root_interval(x: &Iv, k: u32) -> Iv {
    assert!(k > 0);
    assert!(x.lo.signum() > 0, "nth root of interval whose lower endpoint <= 0");
    let lo = dyadic_nth_root_endpoint(&x.lo, k, false);
    let hi = dyadic_nth_root_endpoint(&x.hi, k, true);
    Iv::new(lo, hi)
}

// OLS regression y = intercept + slope*x with interval enclosures.
pub struct Regression {
    pub slope: Iv,
    pub intercept: Iv,
    pub r2: Iv,
    pub sxx: Iv,
    pub syy: Iv,
    pub sxy: Iv,
}

pub fn linreg(xs: &[Iv], ys: &[Iv]) -> Regression {
    assert_eq!(xs.len(), ys.len());
    let n = xs.len() as u32;
    let mut sx = Iv::zero();
    let mut sy = Iv::zero();
    for i in 0..xs.len() {
        sx = sx.add(&xs[i]);
        sy = sy.add(&ys[i]);
    }
    let mx = sx.div_small(n);
    let my = sy.div_small(n);
    let mut sxx = Iv::zero();
    let mut syy = Iv::zero();
    let mut sxy = Iv::zero();
    for i in 0..xs.len() {
        let dx = xs[i].sub(&mx);
        let dy = ys[i].sub(&my);
        sxx = sxx.add(&dx.square());
        syy = syy.add(&dy.square());
        sxy = sxy.add(&dx.mul(&dy));
    }
    let slope = sxy.div_pos(&sxx);
    let intercept = my.sub(&slope.mul(&mx));
    let denom = sxx.mul(&syy);
    let r2 = if denom.lo.signum() > 0 {
        let s2 = sxy.square();
        s2.div_pos(&denom).clamp_zero_to_one()
    } else {
        Iv::from_i128(0)
    };
    Regression { slope, intercept, r2, sxx, syy, sxy }
}
