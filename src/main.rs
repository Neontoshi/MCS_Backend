mod simulation;

use axum::{
    extract::Multipart,
    http::StatusCode,
    response::Json,
    routing::post,
    Router,
};
use serde::{Deserialize, Serialize};
use simulation::{mean, parse_returns_from_bytes, run_parallel, std_dev, FinanceSimulation};
use tower_http::{cors::CorsLayer, services::ServeDir};

#[derive(Serialize)]
struct SimulationResult {
    expected_price: f64,
    std_dev: f64,
    min: f64,
    max: f64,
    percentile_5: f64,
    percentile_95: f64,
}

#[derive(Serialize)]
struct ErrorResponse {
    error: String,
}

#[tokio::main]
async fn main() {
    let app = Router::new()
        .route("/api/simulate", post(simulate_handler))
        // Serves index.html, styles.css, main.js from ./frontend/
        .fallback_service(ServeDir::new("MCS_frontend"))
        .layer(CorsLayer::permissive());

    let listener = tokio::net::TcpListener::bind("0.0.0.0:3000").await.unwrap();
    println!("Server running at http://localhost:3000");
    axum::serve(listener, app).await.unwrap();
}

async fn simulate_handler(
    mut multipart: Multipart,
) -> Result<Json<SimulationResult>, (StatusCode, Json<ErrorResponse>)> {
    let mut csv_bytes: Option<Vec<u8>> = None;
    let mut simulations: usize = 10_000;
    let mut steps: usize = 252;
    let mut initial_price: f64 = 100.0;

    while let Some(field) = multipart.next_field().await.map_err(|e| {
        (
            StatusCode::BAD_REQUEST,
            Json(ErrorResponse { error: e.to_string() }),
        )
    })? {
        let name = field.name().unwrap_or("").to_string();
        match name.as_str() {
            "file" => {
                csv_bytes = Some(
                    field
                        .bytes()
                        .await
                        .map_err(|e| {
                            (
                                StatusCode::BAD_REQUEST,
                                Json(ErrorResponse { error: e.to_string() }),
                            )
                        })?
                        .to_vec(),
                );
            }
            "simulations" => {
                let text = field.text().await.unwrap_or_default();
                simulations = text.parse().unwrap_or(10_000);
                simulations = simulations.clamp(100, 1_000_000);
            }
            "steps" => {
                let text = field.text().await.unwrap_or_default();
                steps = text.parse().unwrap_or(252);
            }
            "initial_price" => {
                let text = field.text().await.unwrap_or_default();
                initial_price = text.parse().unwrap_or(100.0);
            }
            _ => {}
        }
    }

    let bytes = csv_bytes.ok_or_else(|| {
        (
            StatusCode::BAD_REQUEST,
            Json(ErrorResponse {
                error: "No CSV file uploaded".into(),
            }),
        )
    })?;

    let returns = parse_returns_from_bytes(&bytes).map_err(|e| {
        (
            StatusCode::BAD_REQUEST,
            Json(ErrorResponse {
                error: format!("CSV parse error: {e}"),
            }),
        )
    })?;

    if returns.is_empty() {
        return Err((
            StatusCode::BAD_REQUEST,
            Json(ErrorResponse {
                error: "CSV has no data".into(),
            }),
        ));
    }

    // Rayon is CPU-bound — must run on a blocking thread to avoid blocking Tokio
    let result = tokio::task::spawn_blocking(move || {
        let sim = FinanceSimulation {
            returns,
            steps,
            initial_price,
        };
        let mut results = run_parallel(&sim, simulations);
        results.sort_by(|a, b| a.partial_cmp(b).unwrap());

        let avg = mean(&results);
        let sd = std_dev(&results, avg);
        let min = results[0];
        let max = *results.last().unwrap();
        let p5 = results[(results.len() as f64 * 0.05) as usize];
        let p95 = results[(results.len() as f64 * 0.95) as usize];

        SimulationResult {
            expected_price: avg,
            std_dev: sd,
            min,
            max,
            percentile_5: p5,
            percentile_95: p95,
        }
    })
    .await
    .map_err(|e| {
        (
            StatusCode::INTERNAL_SERVER_ERROR,
            Json(ErrorResponse {
                error: e.to_string(),
            }),
        )
    })?;

    Ok(Json(result))
}
