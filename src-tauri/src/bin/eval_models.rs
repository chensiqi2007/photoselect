use std::path::PathBuf;

fn main() {
    #[cfg(not(has_proprietary_ai))]
    {
        eprintln!("eval_models requires the proprietary AI kernel (src/proprietary/).");
        std::process::exit(1);
    }

    #[cfg(has_proprietary_ai)]
    {
        use photoselect_desktop_lib::npu_engine::{
            ComputeBackend, EvalCliOptions, EyeModelTier, NpuEngine,
        };

        let args: Vec<String> = std::env::args().collect();
        let mut manifest: Option<PathBuf> = None;
        let mut baseline_path: Option<PathBuf> = None;
        let mut save_report_path: Option<PathBuf> = None;
        let mut backend_str = String::from("auto");
        let mut model_tier_str = String::from("fast");
        let mut skip_smoke = false;
        let mut summary_mode = false;
        let mut min_eye_acc: Option<f32> = None;
        let mut min_face_recall: Option<f32> = None;
        let mut min_person_f1: Option<f32> = None;

        let mut is_bench = false;
        let mut verify_vault = false;
        let mut model_id = String::from("yunet");
        let mut ep_mode = String::from("openvino_npu");
        let mut batch_size = 1usize;
        let mut custom_h = 640usize;
        let mut custom_w = 640usize;
        let mut warmup = 3usize;
        let mut iterations = 15usize;

        let mut idx = 1;
        while idx < args.len() {
            match args[idx].as_str() {
                "--bench" => {
                    is_bench = true;
                    idx += 1;
                }
                "--verify-vault" => {
                    verify_vault = true;
                    idx += 1;
                }
                "--model" if idx + 1 < args.len() => {
                    model_id = args[idx + 1].clone();
                    idx += 2;
                }
                "--ep" if idx + 1 < args.len() => {
                    ep_mode = args[idx + 1].clone();
                    idx += 2;
                }
                "--batch" if idx + 1 < args.len() => {
                    batch_size = args[idx + 1].parse().unwrap_or(1);
                    idx += 2;
                }
                "--h" if idx + 1 < args.len() => {
                    custom_h = args[idx + 1].parse().unwrap_or(640);
                    idx += 2;
                }
                "--w" if idx + 1 < args.len() => {
                    custom_w = args[idx + 1].parse().unwrap_or(640);
                    idx += 2;
                }
                "--warmup" if idx + 1 < args.len() => {
                    warmup = args[idx + 1].parse().unwrap_or(3);
                    idx += 2;
                }
                "--iters" if idx + 1 < args.len() => {
                    iterations = args[idx + 1].parse().unwrap_or(15);
                    idx += 2;
                }
                "--manifest" if idx + 1 < args.len() => {
                    manifest = Some(PathBuf::from(&args[idx + 1]));
                    idx += 2;
                }
                "--backend" if idx + 1 < args.len() => {
                    backend_str = args[idx + 1].clone();
                    idx += 2;
                }
                "--model-tier" if idx + 1 < args.len() => {
                    model_tier_str = args[idx + 1].clone();
                    idx += 2;
                }
                "--baseline" if idx + 1 < args.len() => {
                    baseline_path = Some(PathBuf::from(&args[idx + 1]));
                    idx += 2;
                }
                "--save-report" if idx + 1 < args.len() => {
                    save_report_path = Some(PathBuf::from(&args[idx + 1]));
                    idx += 2;
                }
                "--skip-smoke" => {
                    skip_smoke = true;
                    idx += 1;
                }
                "--summary" => {
                    summary_mode = true;
                    idx += 1;
                }
                "--fail-below-eye-acc" if idx + 1 < args.len() => {
                    min_eye_acc = args[idx + 1].parse().ok();
                    idx += 2;
                }
                "--fail-below-face-recall" if idx + 1 < args.len() => {
                    min_face_recall = args[idx + 1].parse().ok();
                    idx += 2;
                }
                "--fail-below-person-f1" if idx + 1 < args.len() => {
                    min_person_f1 = args[idx + 1].parse().ok();
                    idx += 2;
                }
                _ => {
                    idx += 1;
                }
            }
        }

        if verify_vault {
            match photoselect_desktop_lib::npu_engine::verify_model_vault() {
                Ok(report) => {
                    println!(
                        "{}",
                        serde_json::to_string_pretty(&report).unwrap_or_else(|e| format!("{e}"))
                    );
                }
                Err(err) => {
                    eprintln!("Vault verification failed: {}", err);
                    std::process::exit(1);
                }
            }
            return;
        }

        if is_bench {
            match NpuEngine::run_onnx_bench(
                &model_id,
                &ep_mode,
                batch_size,
                custom_h,
                custom_w,
                warmup,
                iterations,
            ) {
                Ok(res) => {
                    println!(
                        "{}",
                        serde_json::to_string_pretty(&res).unwrap_or_else(|e| format!("{e}"))
                    );
                }
                Err(err) => {
                    eprintln!("ONNX bench failed: {}", err);
                    std::process::exit(1);
                }
            }
            return;
        }

        let opts = EvalCliOptions {
            manifest_path: manifest,
            backend: ComputeBackend::from_str_opt(Some(backend_str.as_str())),
            model_tier: EyeModelTier::from_str_opt(Some(model_tier_str.as_str())),
            baseline_path,
            save_report_path,
            skip_smoke,
        };

        match photoselect_desktop_lib::npu_engine::run_eval_cli_with_options(opts) {
            Ok(report) => {
                if summary_mode {
                    println!("=== PhotoSelect AI Evaluation Scorecard ===");
                    println!(
                        "Backend: {} -> {} ({}) | Tier: {}",
                        report.requested_backend,
                        report.executed_backend,
                        report.hardware_active_device,
                        EyeModelTier::from_str_opt(Some(model_tier_str.as_str())).as_str()
                    );
                    if report.eye_details.total_samples > 0 {
                        println!(
                            "[Eye Focus]  Acc: {:.2}% | Macro-F1: {:.2}% | Triplet Rank: {:.2}% | Sharp>Soft: {:.2}% | SevereErr: {} | Avg: {:.2}ms (P95 {:.2}ms)",
                            report.eye_details.accuracy * 100.0,
                            report.eye_details.macro_f1 * 100.0,
                            report.eye_details.strict_triplet_ranking_acc * 100.0,
                            report.eye_details.sharp_beats_soft_rate * 100.0,
                            report.eye_details.severe_error_count,
                            report.eye_details.avg_ms,
                            report.eye_details.p95_ms,
                        );
                    }
                    if report.face_detection.total_images > 0 {
                        println!(
                            "[Face Det ]  Recall: {:.2}% ({}/{}) | Avg: {:.2}ms (P95 {:.2}ms)",
                            report.face_detection.overall_recall * 100.0,
                            report.face_detection.passed_images,
                            report.face_detection.total_images,
                            report.face_detection.avg_ms,
                            report.face_detection.p95_ms,
                        );
                        for s in &report.face_detection.by_scenario {
                            println!(
                                "             - {:<14} Recall: {:.2}% ({}/{}) | Avg: {:.2}ms",
                                s.scenario,
                                s.recall * 100.0,
                                s.passed,
                                s.total,
                                s.avg_ms
                            );
                        }
                    }
                    if report.person_clustering.total_images > 0 {
                        println!(
                            "[Person ID]  F1: {:.2}% (P: {:.2}%, R: {:.2}%) | Clusters: {} / {} GT | {}ms",
                            report.person_clustering.f1 * 100.0,
                            report.person_clustering.precision * 100.0,
                            report.person_clustering.recall * 100.0,
                            report.person_clustering.predicted_clusters,
                            report.person_clustering.gt_identities,
                            report.person_clustering.elapsed_ms,
                        );
                    }
                    if report.clustering_f1 > 0.0 || report.best_shot_top1_acc > 0.0 {
                        println!(
                            "[Burst/Best] Clustering F1: {:.2}% (P: {:.2}%, R: {:.2}%) | Best-Shot Top-1: {:.2}%",
                            report.clustering_f1 * 100.0,
                            report.clustering_precision * 100.0,
                            report.clustering_recall * 100.0,
                            report.best_shot_top1_acc * 100.0,
                        );
                    }
                    if let Some(ref diff) = report.regression_diff {
                        println!(
                            "[Regression] Status: {} | dEyeAcc: {:+.2}% | dMacroF1: {:+.2}% | dFaceRec: {:+.2}% | dPersonF1: {:+.2}%",
                            diff.status,
                            diff.delta_eye_acc * 100.0,
                            diff.delta_eye_macro_f1 * 100.0,
                            diff.delta_face_recall * 100.0,
                            diff.delta_person_f1 * 100.0,
                        );
                    }
                    println!("Total eval time: {} ms", report.total_eval_ms);
                } else {
                    println!(
                        "{}",
                        serde_json::to_string_pretty(&report).unwrap_or_else(|e| format!("{e}"))
                    );
                }

                // CI Regression Gates
                let mut gate_failed = false;
                if let Some(th) = min_eye_acc {
                    if report.eye_3class_acc < th {
                        eprintln!(
                            "GATE FAILED: eye_3class_acc {:.4} < threshold {:.4}",
                            report.eye_3class_acc, th
                        );
                        gate_failed = true;
                    }
                }
                if let Some(th) = min_face_recall {
                    if report.face_detection.overall_recall < th {
                        eprintln!(
                            "GATE FAILED: face_detection.overall_recall {:.4} < threshold {:.4}",
                            report.face_detection.overall_recall, th
                        );
                        gate_failed = true;
                    }
                }
                if let Some(th) = min_person_f1 {
                    if report.person_clustering.f1 < th {
                        eprintln!(
                            "GATE FAILED: person_clustering.f1 {:.4} < threshold {:.4}",
                            report.person_clustering.f1, th
                        );
                        gate_failed = true;
                    }
                }
                if let Some(ref diff) = report.regression_diff {
                    if diff.status == "REGRESSED" {
                        eprintln!("GATE FAILED: regression detected vs baseline!");
                        gate_failed = true;
                    }
                }
                if gate_failed {
                    std::process::exit(2);
                }
            }
            Err(err) => {
                eprintln!("Evaluation failed: {}", err);
                std::process::exit(1);
            }
        }
    }
}
