//! 그룹 비교 통계: Student's t-test(대조군과 1:1, 양측) · 일원 분산분석(ANOVA) + Dunnett(대조군과 여러 그룹, 양측)
//! 분포 함수는 직접 구현: ln Γ(Lanczos), 정규화 불완전 베타(연분수), 정규 분포(불완전 감마)

use serde_json::{json, Value};

use crate::Error;

/// ln Γ(x) (Lanczos, g = 7, 계수 9개 — 상대 오차 약 1e-15)
pub fn ln_gamma(x: f64) -> f64 {
    const G: [f64; 9] = [
        0.999_999_999_999_809_9,
        676.520_368_121_885_1,
        -1_259.139_216_722_402_8,
        771.323_428_777_653_1,
        -176.615_029_162_140_6,
        12.507_343_278_686_905,
        -0.138_571_095_265_720_12,
        9.984_369_578_019_572e-6,
        1.505_632_735_149_311_6e-7,
    ];
    use std::f64::consts::PI;
    if x < 0.5 {
        return (PI / (PI * x).sin()).ln() - ln_gamma(1.0 - x);
    }
    let x = x - 1.0;
    let t = x + 7.5;
    let mut a = G[0];
    for (i, &g) in G.iter().enumerate().skip(1) {
        a += g / (x + i as f64);
    }
    0.5 * (2.0 * PI).ln() + (x + 0.5) * t.ln() - t + a.ln()
}

/// 정규화 불완전 베타 함수 I_x(a, b)
pub fn betai(a: f64, b: f64, x: f64) -> f64 {
    if !(x > 0.0) {
        return 0.0;
    }
    if x >= 1.0 {
        return 1.0;
    }
    let lbt = ln_gamma(a + b) - ln_gamma(a) - ln_gamma(b) + a * x.ln() + b * (1.0 - x).ln();
    if x < (a + 1.0) / (a + b + 2.0) {
        lbt.exp() * betacf(a, b, x) / a
    } else {
        1.0 - lbt.exp() * betacf(b, a, 1.0 - x) / b
    }
}

fn betacf(a: f64, b: f64, x: f64) -> f64 {
    const EPS: f64 = 1e-16;
    const FPMIN: f64 = 1e-300;
    let (qab, qap, qam) = (a + b, a + 1.0, a - 1.0);
    let mut c = 1.0;
    let mut d = 1.0 - qab * x / qap;
    if d.abs() < FPMIN {
        d = FPMIN;
    }
    d = 1.0 / d;
    let mut h = d;
    for m in 1..20000 {
        let m = m as f64;
        let m2 = 2.0 * m;
        let aa = m * (b - m) * x / ((qam + m2) * (a + m2));
        d = 1.0 + aa * d;
        if d.abs() < FPMIN {
            d = FPMIN;
        }
        c = 1.0 + aa / c;
        if c.abs() < FPMIN {
            c = FPMIN;
        }
        d = 1.0 / d;
        h *= d * c;
        let aa = -(a + m) * (qab + m) * x / ((a + m2) * (qap + m2));
        d = 1.0 + aa * d;
        if d.abs() < FPMIN {
            d = FPMIN;
        }
        c = 1.0 + aa / c;
        if c.abs() < FPMIN {
            c = FPMIN;
        }
        d = 1.0 / d;
        let del = d * c;
        h *= del;
        if (del - 1.0).abs() < EPS {
            break;
        }
    }
    h
}

/// 정규화 위쪽 불완전 감마 Q(a, x)
fn gammq(a: f64, x: f64) -> f64 {
    if x <= 0.0 {
        return 1.0;
    }
    let lg = ln_gamma(a);
    if x < a + 1.0 {
        // 급수 (P를 구해 1 − P)
        let (mut ap, mut sum) = (a, 1.0 / a);
        let mut del = sum;
        for _ in 0..10000 {
            ap += 1.0;
            del *= x / ap;
            sum += del;
            if del.abs() < sum.abs() * 1e-17 {
                break;
            }
        }
        1.0 - sum * (-x + a * x.ln() - lg).exp()
    } else {
        // 연분수 (Lentz)
        const FPMIN: f64 = 1e-300;
        let mut b = x + 1.0 - a;
        let mut c = 1.0 / FPMIN;
        let mut d = 1.0 / b;
        let mut h = d;
        for i in 1..10000 {
            let an = -(i as f64) * (i as f64 - a);
            b += 2.0;
            d = an * d + b;
            if d.abs() < FPMIN {
                d = FPMIN;
            }
            c = b + an / c;
            if c.abs() < FPMIN {
                c = FPMIN;
            }
            d = 1.0 / d;
            let del = d * c;
            h *= del;
            if (del - 1.0).abs() < 1e-16 {
                break;
            }
        }
        (-x + a * x.ln() - lg).exp() * h
    }
}

/// 상보 오차 함수 erfc(z) = Q(1/2, z²)
pub fn erfc(z: f64) -> f64 {
    if z >= 0.0 {
        gammq(0.5, z * z)
    } else {
        2.0 - gammq(0.5, z * z)
    }
}

/// 표준 정규 분포 누적 Φ(x)
pub fn norm_cdf(x: f64) -> f64 {
    0.5 * erfc(-x / std::f64::consts::SQRT_2)
}

/// t 분포 양측 p (|T| ≥ |t|), 자유도 df
pub fn t_p2(t: f64, df: f64) -> f64 {
    if !t.is_finite() {
        return if t.is_nan() { f64::NAN } else { 0.0 };
    }
    betai(df / 2.0, 0.5, df / (df + t * t))
}

/// F 분포 위쪽 꼬리 P(F' ≥ f)
pub fn f_sf(f: f64, d1: f64, d2: f64) -> f64 {
    if !(f > 0.0) {
        return 1.0;
    }
    if !f.is_finite() {
        return 0.0;
    }
    betai(d2 / 2.0, d1 / 2.0, d2 / (d2 + d1 * f))
}

fn simpson(f: impl Fn(f64) -> f64, a: f64, b: f64, n: usize) -> f64 {
    let n = n.max(2) + n % 2;
    let h = (b - a) / n as f64;
    let mut s = f(a) + f(b);
    for k in 1..n {
        s += f(a + k as f64 * h) * if k % 2 == 1 { 4.0 } else { 2.0 };
    }
    s * h / 3.0
}

/// Dunnett 분포: P(모든 j에서 |T_j| < c). T_j = Z_j / S, 상관 ρ_jk = λ_j λ_k (λ_j = √(n_j / (n_j + n_0))),
/// S = √(χ²_ν / ν). 공통 요인 w와 S에 대한 이중 적분 (Dunnett 1955의 표현)
pub fn dunnett_cdf(c: f64, lam: &[f64], nu: f64) -> f64 {
    if !(c > 0.0) {
        return 0.0;
    }
    let sig: Vec<f64> = lam.iter().map(|l| (1.0 - l * l).max(1e-300).sqrt()).collect();
    let phi = |w: f64| (-0.5 * w * w).exp() / (2.0 * std::f64::consts::PI).sqrt();
    let inner = |s: f64| -> f64 {
        simpson(
            |w| {
                let mut p = phi(w);
                if p < 1e-300 {
                    return 0.0;
                }
                for (l, sg) in lam.iter().zip(&sig) {
                    p *= norm_cdf((c * s - l * w) / sg) - norm_cdf((-c * s - l * w) / sg);
                }
                p
            },
            -9.0,
            9.0,
            240,
        )
    };
    if !nu.is_finite() || nu > 1e6 {
        return inner(1.0).clamp(0.0, 1.0);
    }
    let lnk = std::f64::consts::LN_2 + (nu / 2.0) * (nu / 2.0).ln() - ln_gamma(nu / 2.0);
    let dens = |s: f64| if s <= 0.0 { 0.0 } else { (lnk + (nu - 1.0) * s.ln() - nu * s * s / 2.0).exp() };
    let (lo, hi) = if nu >= 10.0 {
        let sd = 1.0 / (2.0 * nu).sqrt();
        ((1.0 - 14.0 * sd).max(0.0), 1.0 + 14.0 * sd)
    } else {
        (0.0, ((nu + 12.0 * (2.0 * nu).sqrt() + 40.0) / nu).sqrt())
    };
    simpson(|s| dens(s) * inner(s), lo, hi, 400).clamp(0.0, 1.0)
}

#[derive(Clone, Copy, Debug)]
pub struct Desc {
    pub n: usize,
    pub mean: f64,
    pub var: f64,
}

pub fn desc(x: &[f64]) -> Desc {
    let n = x.len();
    if n == 0 {
        return Desc { n, mean: f64::NAN, var: f64::NAN };
    }
    let mean = x.iter().sum::<f64>() / n as f64;
    let var = if n > 1 { x.iter().map(|v| (v - mean).powi(2)).sum::<f64>() / (n - 1) as f64 } else { f64::NAN };
    Desc { n, mean, var }
}

/// 두 독립 표본 Student's t-test (등분산, 양측): (t, 자유도, p) — x가 처리군, y가 대조군
pub fn ttest(x: &[f64], y: &[f64]) -> (f64, f64, f64) {
    let (a, b) = (desc(x), desc(y));
    let df = (a.n + b.n) as f64 - 2.0;
    if df < 1.0 {
        return (f64::NAN, df, f64::NAN);
    }
    let va = if a.n > 1 { a.var } else { 0.0 };
    let vb = if b.n > 1 { b.var } else { 0.0 };
    let sp2 = ((a.n as f64 - 1.0) * va + (b.n as f64 - 1.0) * vb) / df;
    let se = (sp2 * (1.0 / a.n as f64 + 1.0 / b.n as f64)).sqrt();
    if !(se > 0.0) {
        return (f64::NAN, df, f64::NAN);
    }
    let t = (a.mean - b.mean) / se;
    (t, df, t_p2(t, df))
}

/// 일원 분산분석: (F, 자유도1, 자유도2, p, 군내 평균제곱)
pub fn anova(g: &[Vec<f64>]) -> (f64, f64, f64, f64, f64) {
    let k = g.len() as f64;
    let n: usize = g.iter().map(|x| x.len()).sum();
    let all = g.iter().flatten().sum::<f64>() / n.max(1) as f64;
    let (mut ssb, mut ssw) = (0f64, 0f64);
    for x in g {
        let d = desc(x);
        if d.n == 0 {
            continue;
        }
        ssb += d.n as f64 * (d.mean - all).powi(2);
        ssw += x.iter().map(|v| (v - d.mean).powi(2)).sum::<f64>();
    }
    let (d1, d2) = (k - 1.0, n as f64 - k);
    if d1 < 1.0 || d2 < 1.0 {
        return (f64::NAN, d1, d2, f64::NAN, f64::NAN);
    }
    let msw = ssw / d2;
    let f = (ssb / d1) / msw;
    (f, d1, d2, if msw > 0.0 { f_sf(f, d1, d2) } else { f64::NAN }, msw)
}

/// Dunnett (양측, 단일 단계): 대조군 ctl과 나머지 그룹 각각 → (그룹 번호, t, p)
pub fn dunnett(g: &[Vec<f64>], ctl: usize) -> Vec<(usize, f64, f64)> {
    let (_, _, nu, _, msw) = anova(g);
    let d0 = desc(&g[ctl]);
    let idx: Vec<usize> = (0..g.len()).filter(|&i| i != ctl).collect();
    let lam: Vec<f64> = idx.iter().map(|&i| (g[i].len() as f64 / (g[i].len() as f64 + d0.n as f64)).sqrt()).collect();
    idx.iter()
        .map(|&i| {
            let di = desc(&g[i]);
            let se = (msw * (1.0 / di.n as f64 + 1.0 / d0.n as f64)).sqrt();
            if !(se > 0.0) || !nu.is_finite() || nu < 1.0 {
                return (i, f64::NAN, f64::NAN);
            }
            let t = (di.mean - d0.mean) / se;
            (i, t, (1.0 - dunnett_cdf(t.abs(), &lam, nu)).clamp(0.0, 1.0))
        })
        .collect()
}

/// 그룹 비교 명령: {groups: [[값…], …], test: "dunnett"|"ttest", control: 0}
pub fn groupstat(a: &Value) -> Result<Value, Error> {
    let g: Vec<Vec<f64>> = a
        .get("groups")
        .and_then(|v| v.as_array())
        .map(|v| v.iter().map(|x| x.as_array().map(|y| y.iter().filter_map(|z| z.as_f64()).filter(|z| z.is_finite()).collect()).unwrap_or_default()).collect())
        .unwrap_or_default();
    if g.len() < 2 {
        return Err(Error::msg("비교하려면 그룹이 2개 이상 필요함"));
    }
    let ctl = (a.get("control").and_then(|v| v.as_u64()).unwrap_or(0) as usize).min(g.len() - 1);
    if g[ctl].is_empty() {
        return Err(Error::msg("대조군에 값이 없음"));
    }
    let test = a.get("test").and_then(|v| v.as_str()).unwrap_or("dunnett");
    let nn = |v: f64| if v.is_finite() { json!(v) } else { json!(null) };
    let groups: Vec<Value> = g
        .iter()
        .map(|x| {
            let d = desc(x);
            let sd = d.var.sqrt();
            json!({"n": d.n, "mean": nn(d.mean), "sd": nn(sd), "sem": if d.n > 1 { nn(sd / (d.n as f64).sqrt()) } else { json!(null) }})
        })
        .collect();
    let mut comps = Vec::new();
    let mut an = json!(null);
    if test == "ttest" {
        for i in (0..g.len()).filter(|&i| i != ctl) {
            if g[i].is_empty() {
                comps.push(json!({"g": i, "t": null, "df": null, "p": null}));
                continue;
            }
            let (t, df, p) = ttest(&g[i], &g[ctl]);
            comps.push(json!({"g": i, "t": nn(t), "df": nn(df), "p": nn(p)}));
        }
    } else {
        let gg: Vec<Vec<f64>> = g.iter().filter(|x| !x.is_empty()).cloned().collect();
        let map: Vec<usize> = (0..g.len()).filter(|&i| !g[i].is_empty()).collect();
        let c2 = map.iter().position(|&i| i == ctl).unwrap_or(0);
        let (f, d1, d2, p, _) = anova(&gg);
        an = json!({"F": nn(f), "df1": d1, "df2": d2, "p": nn(p)});
        for (i, t, pv) in dunnett(&gg, c2) {
            comps.push(json!({"g": map[i], "t": nn(t), "df": d2, "p": nn(pv)}));
        }
    }
    Ok(json!({"test": test, "control": ctl, "groups": groups, "comps": comps, "anova": an}))
}
