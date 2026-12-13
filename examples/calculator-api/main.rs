use axum::{
    http::StatusCode,
    response::{IntoResponse, Response},
    routing::{get, post},
    Json, Router,
};
use serde::Deserialize;
use serde_json::{json, Value};

const OPERATIONS: [(&str, &str, &str); 7] = [
    ("add", "Adds two numbers together", "+"),
    (
        "subtract",
        "Subtracts the second number from the first",
        "-",
    ),
    ("multiply", "Multiplies two numbers together", "\u{00d7}"),
    (
        "divide",
        "Divides the first number by the second",
        "\u{00f7}",
    ),
    (
        "power",
        "Raises the first number to the power of the second",
        "^",
    ),
    ("modulo", "Returns the remainder of division", "%"),
    ("floor_divide", "Integer division (floor of quotient)", "//"),
];

#[derive(Deserialize)]
struct Calculation {
    a: f64,
    b: f64,
    operation: String,
}

fn metadata(mut result: Value) -> Value {
    result["request_id"] = json!(uuid::Uuid::new_v4());
    result["timestamp"] = json!(chrono::Utc::now().naive_utc().to_string().replace(' ', "T"));
    result
}

fn error(status: StatusCode, code: &str, message: &str, field: Option<&str>) -> Response {
    (
        status,
        Json(metadata(
            json!({"error": {"code": code, "message": message, "field": field}}),
        )),
    )
        .into_response()
}

fn overflow(message: &str) -> Response {
    error(
        StatusCode::UNPROCESSABLE_ENTITY,
        "OVERFLOW_ERROR",
        message,
        None,
    )
}

async fn operations() -> Json<Value> {
    let operations: Vec<_> = OPERATIONS.iter().map(|(name, description, symbol)| {
        json!({"name": name, "description": description, "symbol": symbol})
    }).collect();
    Json(json!({"count": operations.len(), "operations": operations}))
}

async fn calculate(Json(input): Json<Calculation>) -> Response {
    let Calculation { a, b, operation } = input;
    if b == 0.0 && matches!(operation.as_str(), "divide" | "modulo" | "floor_divide") {
        return error(
            StatusCode::BAD_REQUEST,
            "DIVISION_BY_ZERO",
            "Cannot divide by zero",
            Some("b"),
        );
    }
    if !a.is_finite() || !b.is_finite() || a.abs() > 1e308 || b.abs() > 1e308 {
        return error(
            StatusCode::UNPROCESSABLE_ENTITY,
            "VALIDATION_ERROR",
            "Invalid operands",
            None,
        );
    }
    let (result, overflow_message) = match operation.as_str() {
        "add" => (a + b, "Addition result too large"),
        "subtract" => (a - b, "Subtraction result too large"),
        "multiply" => (a * b, "Multiplication result too large"),
        "divide" => (a / b, "Result exceeds maximum representable value"),
        "power" => {
            if a == 0.0 && b < 0.0 {
                return error(
                    StatusCode::BAD_REQUEST,
                    "INVALID_OPERATION",
                    "Cannot raise zero to a negative power",
                    None,
                );
            }
            if b.abs() > 1_000.0 {
                return overflow("Exponent too large (max 1000)");
            }
            let result = a.powf(b);
            if result.is_nan() {
                return overflow("Power computation failed: math domain error");
            }
            if result.is_infinite() {
                return overflow("Power computation failed: math range error");
            }
            (result, "Power result too large")
        }
        "modulo" | "floor_divide" => {
            // Python's remainder has the sign of the divisor. Derive the
            // quotient from the remainder to avoid rounding a/b across an integer.
            let mut remainder = a % b;
            let mut quotient = (a - remainder) / b;
            if remainder == 0.0 {
                remainder = 0.0_f64.copysign(b);
            } else if remainder.is_sign_negative() != b.is_sign_negative() {
                remainder += b;
                quotient -= 1.0;
            }
            let result = if operation == "modulo" {
                remainder
            } else if quotient == 0.0 {
                0.0_f64.copysign(a / b)
            } else {
                quotient.round()
            };
            (result, "Result exceeds maximum representable value")
        }
        _ => {
            return error(
                StatusCode::BAD_REQUEST,
                "INVALID_OPERATION",
                "Unsupported operation",
                Some("operation"),
            )
        }
    };
    if result.abs() > 1e308 {
        return overflow(overflow_message);
    }
    Json(metadata(json!({
        "result": result,
        "operation": operation,
        "operands": {"a": a, "b": b},
    })))
    .into_response()
}

#[tokio::main]
async fn main() -> anyhow::Result<()> {
    let port = std::env::var("PORT").unwrap_or_else(|_| "3000".into());
    let listener = tokio::net::TcpListener::bind(format!("127.0.0.1:{port}")).await?;
    let app = Router::new()
        .route("/operations", get(operations))
        .route("/calculate", post(calculate));
    axum::serve(listener, app).await?;
    Ok(())
}
