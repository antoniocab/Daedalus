//! Pure routing for opted-in team cycles. No provider calls or effort changes.
use crate::effort::{Complexity, classify};

#[derive(Debug, PartialEq, Eq)]
pub enum Route {
    Fixed,
    Autonomous,
    Parallel(usize),
}

pub struct Decision {
    pub route: Route,
    pub complexity: Complexity,
    pub reason: &'static str,
}

pub fn decide(task: &str, files: usize, attempts: u8, budget: usize, width: usize) -> Decision {
    let (complexity, why) = classify(task);
    let (route, reason) = if complexity == Complexity::Simple {
        (Route::Fixed, why)
    } else if budget < 5 {
        (
            Route::Fixed,
            "Sin margen para diagnóstico, corrección y revisión",
        )
    } else if attempts == 1 {
        (Route::Fixed, "Un único intento autorizado")
    } else if complexity == Complexity::Complex && files >= 2 && width >= 2 && budget >= 6 {
        // Reserve plan + diagnosis + targeted correction + review.
        (Route::Parallel(width.min(files).min(budget - 4)), why)
    } else {
        (
            Route::Autonomous,
            if complexity == Complexity::Complex {
                "El alcance, el paralelismo o el presupuesto limitan el reparto"
            } else {
                "Una tarea con margen para corrección dirigida"
            },
        )
    };
    Decision {
        route,
        complexity,
        reason,
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    #[test]
    fn route_reserves_repair_and_review() {
        use Route::*;
        let complex = "Diagnostica el fallo, corrige el código y añade pruebas";
        assert_eq!(decide("Corrige una errata", 4, 3, 10, 4).route, Fixed);
        assert_eq!(decide("Corrige el reloj", 2, 3, 6, 2).route, Autonomous);
        assert_eq!(decide(complex, 4, 1, 10, 4).route, Fixed);
        assert_eq!(decide(complex, 4, 3, 4, 4).route, Fixed);
        assert_eq!(decide(complex, 4, 3, 5, 4).route, Autonomous);
        assert_eq!(decide(complex, 1, 3, 10, 4).route, Autonomous);
        assert_eq!(decide(complex, 4, 3, 10, 1).route, Autonomous);
        assert_eq!(decide(complex, 4, 3, 6, 4).route, Parallel(2));
        assert_eq!(decide(complex, 3, 3, 10, 4).route, Parallel(3));
        assert_eq!(decide(complex, 4, 3, 10, 2).route, Parallel(2));
    }
}
