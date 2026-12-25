//! Deterministic sample store through June 30, 2026. Both comparison windows
//! derive from the same 180 daily observations and four channels.
pub const CHANNELS: [&str; 4] = ["Web store", "Social", "Retail", "Partners"];
pub const TITLES: [&str; 3] = ["Revenue", "Orders", "Avg. order value"];
pub const PERIODS: [usize; 3] = [7, 30, 90];
pub const TOTAL: usize = 180;
#[derive(Default, Clone, Copy)]
struct Sales {
    net: f32,
    orders: f32,
}
impl Sales {
    fn value(self, metric: usize) -> f32 {
        match metric {
            0 => self.net,
            1 => self.orders,
            _ => self.net / self.orders.max(1.),
        }
    }
    fn add(&mut self, s: Sales) {
        self.net += s.net;
        self.orders += s.orders
    }
}
pub struct Data {
    rows: [[Sales; 4]; TOTAL],
}
impl Data {
    pub fn sample() -> Self {
        Self {
            rows: std::array::from_fn(|i| {
                std::array::from_fn(|j| {
                    let t = i as f32;
                    let phase = j as f32;
                    let trend = 0.85
                        + t / 420.
                        + (t * 0.221 + phase).sin() * 0.18
                        + (t * 0.83 - phase).cos() * 0.11
                        + (t * 1.79 + phase).sin() * 0.07;
                    let spike = (1. - ((t - 173.) / 5.).abs()).max(0.) * 0.39;
                    let orders = ([22., 13., 8., 5.][j] * (trend + spike)).round();
                    let price = 64.
                        + (t * 0.37 + phase).cos() * 9.
                        + (t * 0.85 + phase).sin() * 5.
                        + phase * 3.;
                    Sales {
                        net: (price * orders).round(),
                        orders,
                    }
                })
            }),
        }
    }
    pub fn value(&self, metric: usize, channel: Option<usize>, end: usize, len: usize) -> f32 {
        let mut sum = Sales::default();
        for row in &self.rows[end - len..end] {
            if let Some(j) = channel {
                sum.add(row[j])
            } else {
                for &s in row {
                    sum.add(s)
                }
            }
        }
        sum.value(metric)
    }
    pub fn series(&self, m: usize, channel: Option<usize>, len: usize, prior: bool) -> Vec<f32> {
        let end = if prior { TOTAL - len } else { TOTAL };
        (end - len..end)
            .map(|i| self.value(m, channel, i + 1, 1))
            .collect()
    }
    pub fn shares(&self, len: usize) -> [f32; 4] {
        let total = self.value(0, None, TOTAL, len);
        std::array::from_fn(|j| self.value(0, Some(j), TOTAL, len) / total)
    }
}
pub fn date(index: usize) -> String {
    let mut day = index + 2;
    for (name, len) in [
        ("Jan", 31),
        ("Feb", 28),
        ("Mar", 31),
        ("Apr", 30),
        ("May", 31),
        ("Jun", 30),
    ] {
        if day <= len {
            return format!("{name} {day:02}");
        }
        day -= len;
    }
    unreachable!()
}
pub fn formatted(m: usize, value: f32) -> String {
    let n = value.round() as u32;
    let prefix = if m == 1 { "" } else { "$" };
    if m == 2 {
        return format!("${value:.2}");
    }
    if n < 1000 {
        return format!("{prefix}{n}");
    }
    format!("{prefix}{},{:03}", n / 1000, n % 1000)
}
#[test]
fn periods_and_weighted_average() {
    let data = Data::sample();
    assert_eq!(date(TOTAL - 1), "Jun 30");
    for n in PERIODS {
        assert!((data.shares(n).iter().sum::<f32>() - 1.).abs() < 1e-5);
        assert_eq!(
            data.value(0, None, TOTAL, n),
            data.series(0, None, n, false).iter().sum::<f32>()
        );
        assert_eq!(
            data.value(2, None, TOTAL, n),
            data.value(0, None, TOTAL, n) / data.value(1, None, TOTAL, n)
        );
    }
}
