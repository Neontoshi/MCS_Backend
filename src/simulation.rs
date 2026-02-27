use rand::prelude::*;
use rayon::prelude::*;

pub struct FinanceSimulation {
    pub returns: Vec<f64>,
    pub steps: usize,
    pub initial_price: f64,
}

impl FinanceSimulation {
    pub fn run(&self, rng: &mut impl Rng) -> f64 {
        let mut price = self.initial_price;
        for _ in 0..self.steps {
            let idx = rng.gen_range(0..self.returns.len());
            let r = self.returns[idx];
            price *= 1.0 + r;
        }
        price
    }
}

pub fn run_parallel(sim: &FinanceSimulation, n: usize) -> Vec<f64> {
    (0..n)
        .into_par_iter()
        .map_init(rand::thread_rng, |rng, _| sim.run(rng))
        .collect()
}
pub fn mean(data: &[f64]) -> f64 {
    data.iter().sum::<f64>() / data.len() as f64
}

pub fn std_dev(data: &[f64], mean: f64) -> f64 {
    let variance = data.iter().map(|x| (x - mean).powi(2)).sum::<f64>() / data.len() as f64;
    variance.sqrt()
}

pub fn parse_returns_from_bytes(
    bytes: &[u8],
) -> Result<Vec<f64>, Box<dyn std::error::Error + Send + Sync>> {
    let mut rdr = csv::Reader::from_reader(bytes);
    let mut returns = Vec::new();
    for result in rdr.records() {
        let record = result?;
        let value: f64 = record.get(0).unwrap().parse()?;
        returns.push(value);
    }
    Ok(returns)
}