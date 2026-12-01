use crate::estimator::{
    classifier::estimate,
    types::{
        Hardware,
        Model,
        ExecutionClass,
        Estimate,
    },
};
use serde::Serialize;

#[derive(Debug, Serialize)]
pub struct ModelRecommendation {
    pub model: Model,
    pub estimate: Estimate,
}

pub fn get_recommendations(
    hardware: &Hardware,
    models: &[Model],
) -> Vec<ModelRecommendation> {

    models
        .iter()
        .filter_map(|model| {
            let result = estimate(hardware, model);

            if matches!(&result.class, ExecutionClass::RunWell) {
                Some(ModelRecommendation {
                    model: model.clone(),
                    estimate: result,
                })
            } else {
                None
            }
        })
        .collect()
}