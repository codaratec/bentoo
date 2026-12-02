// SPDX-License-Identifier: MIT
// Copyright (c) 2026 The bentoo authors
//! Pure selection and budget accounting from the historical check runner.
use super::{invalid, Plan, PlannedStep};
use crate::ci_catalog::tier::Tier;
use serde::Serialize;
use std::{
    collections::{BTreeMap, BTreeSet},
    io,
};
#[derive(Debug, Clone, Copy, PartialEq, Eq, Serialize)]
#[serde(rename_all = "lowercase")]
pub enum Mode {
    Affected,
    Full,
    Release,
}
#[derive(Debug, Clone, Serialize)]
pub struct SelectionOptions {
    pub mode: Mode,
    pub deep: bool,
    pub platform: String,
    pub workers: usize,
    pub budget_seconds: f64,
    pub estimates_ms: BTreeMap<String, u64>,
    pub only: Vec<String>,
}
impl Default for SelectionOptions {
    fn default() -> Self {
        Self {
            mode: Mode::Affected,
            deep: false,
            platform: if cfg!(windows) {
                "windows"
            } else if cfg!(target_os = "macos") {
                "macos"
            } else {
                "linux"
            }
            .into(),
            workers: 4,
            budget_seconds: 15.,
            estimates_ms: BTreeMap::new(),
            only: vec![],
        }
    }
}
#[derive(Debug, Clone, Serialize)]
pub struct Chosen {
    pub step_id: String,
    pub why: String,
    pub always: bool,
    pub needs: Vec<String>,
}
#[derive(Debug, Clone, Serialize)]
pub struct Left {
    pub step_id: String,
    pub reason: String,
}
#[derive(Debug, Clone, Serialize)]
pub struct Selection {
    pub chosen: Vec<Chosen>,
    pub left: Vec<Left>,
    pub builds: Vec<String>,
    pub unreached: usize,
    pub estimated_budget_seconds: f64,
    pub execution_status: &'static str,
}
fn estimate(s: &PlannedStep, opts: &SelectionOptions) -> f64 {
    *opts.estimates_ms.get(&s.step.signature).unwrap_or(&2000) as f64 / 1000.
}
pub fn select(plan: &Plan, opts: &SelectionOptions) -> io::Result<Selection> {
    if !matches!(opts.platform.as_str(), "linux" | "macos" | "windows")
        || opts.workers == 0
        || opts.workers > 256
        || !opts.budget_seconds.is_finite()
        || opts.budget_seconds < 0.
    {
        return Err(invalid(
            "invalid native selection platform, workers or budget",
        ));
    }
    let linux_only: BTreeSet<_> = plan
        .catalog
        .jobs
        .iter()
        .filter(|j| {
            j.steps.iter().any(|i| {
                super::graph::rx(
                    r"(?-u:\b)sudo apt-get(?-u:\b)|(?-u:\b)xvfb-run(?-u:\b)|/proc/sys(?-u:\b)",
                )
                .is_match(&plan.catalog.steps[*i].run)
            })
        })
        .map(|j| j.id.clone())
        .collect();
    let here = |s: &PlannedStep| {
        s.step.platform == opts.platform
            || (s.step.platform == "linux"
                && opts.platform == "macos"
                && !linux_only.contains(&s.step.job))
    };
    let tier = if opts.deep || opts.mode == Mode::Release {
        Tier::Deep
    } else if opts.mode == Mode::Affected {
        Tier::Fast
    } else {
        Tier::Full
    };
    let mut chosen: Vec<(&PlannedStep, String, bool)> = vec![];
    let mut left = vec![];
    let mut builds = BTreeSet::new();
    let mut spent = 0.;
    if opts.mode == Mode::Release {
        for s in &plan.rigs {
            let Some(distance) = s.distance else { continue };
            if !here(s) {
                left.push(Left {
                    step_id: s.step.id.clone(),
                    reason: format!(
                        "needs a {} runner ({} tier)",
                        s.step.platform,
                        s.step.tier.tier.as_str()
                    ),
                });
                continue;
            }
            if s.step.tier.tier == Tier::Deep && !opts.deep {
                left.push(Left {
                    step_id: s.step.id.clone(),
                    reason: format!("deep tier: {}", s.step.tier.why),
                });
                continue;
            }
            chosen.push((
                s,
                format!("distance {distance} ({})", s.via.as_deref().unwrap_or("")),
                true,
            ));
        }
        for (s, _, _) in &chosen {
            builds.extend(s.builds.iter().cloned());
            builds.extend(
                s.step
                    .job_providers
                    .iter()
                    .filter_map(|p| p.strip_prefix("build:"))
                    .map(String::from),
            );
        }
    } else if opts.mode == Mode::Affected {
        builds.extend(plan.want_builds.iter().cloned());
        for s in &plan.rigs {
            if s.distance == Some(0) && s.step.tier.tier == Tier::Fast {
                builds.extend(s.builds.iter().cloned());
            }
        }
        let mut candidates = vec![];
        for s in &plan.rigs {
            let Some(distance) = s.distance else { continue };
            if !tier.contains(s.step.tier.tier) {
                left.push(Left {
                    step_id: s.step.id.clone(),
                    reason: format!("{} tier: {}", s.step.tier.tier.as_str(), s.step.tier.why),
                });
                continue;
            }
            if !here(s) {
                left.push(Left {
                    step_id: s.step.id.clone(),
                    reason: format!("needs a {} runner", s.step.platform),
                });
                continue;
            }
            let missing = s
                .builds
                .iter()
                .filter(|a| !builds.contains(*a))
                .cloned()
                .collect::<Vec<_>>();
            if !missing.is_empty() {
                left.push(Left {
                    step_id: s.step.id.clone(),
                    reason: format!(
                        "reads {}'s shell, which this diff does not rebuild",
                        missing.join(", ")
                    ),
                });
                continue;
            }
            let load = !s.builds.is_empty()
                && s.step.tier.entries.iter().any(|idx| {
                    plan.catalog.tier_policy.entries[*idx]
                        .why
                        .contains("headless load")
                });
            if s.step.tier.pin {
                chosen.push((
                    s,
                    format!(
                        "pinned ({}), distance {distance}",
                        s.step.tier.why.split(':').next().unwrap_or("")
                    ),
                    true,
                ));
            } else if load {
                chosen.push((s, format!("headless load of {}", s.builds.join(", ")), true));
            } else if distance <= 1 {
                chosen.push((
                    s,
                    format!("distance {distance} ({})", s.via.as_deref().unwrap_or("")),
                    true,
                ));
            } else {
                candidates.push(s);
            }
        }
        spent = chosen
            .iter()
            .map(|(s, _, _)| estimate(s, opts))
            .sum::<f64>()
            / opts.workers as f64;
        candidates.sort_by(|a, b| {
            a.distance
                .cmp(&b.distance)
                .then_with(|| estimate(a, opts).total_cmp(&estimate(b, opts)))
        });
        for s in candidates {
            let cost = estimate(s, opts) / opts.workers as f64;
            let distance = s.distance.unwrap();
            if spent + cost <= opts.budget_seconds {
                chosen.push((
                    s,
                    format!(
                        "distance {distance} ({}), within the budget",
                        s.via.as_deref().unwrap_or("")
                    ),
                    false,
                ));
                spent += cost;
            } else {
                left.push(Left {
                    step_id: s.step.id.clone(),
                    reason: format!(
                        "distance {distance}: over the {} s budget",
                        opts.budget_seconds
                    ),
                });
            }
        }
        builds = chosen
            .iter()
            .flat_map(|(s, _, _)| s.builds.iter().cloned())
            .collect();
    } else {
        for s in &plan.rigs {
            if !tier.contains(s.step.tier.tier) {
                left.push(Left {
                    step_id: s.step.id.clone(),
                    reason: format!("{} tier: {}", s.step.tier.tier.as_str(), s.step.tier.why),
                });
                continue;
            }
            if !opts.only.is_empty()
                && !opts.only.iter().any(|term| {
                    std::iter::once(s.step.id.as_str())
                        .chain(std::iter::once(s.step.legacy_id.as_str()))
                        .chain(std::iter::once(s.step.name.as_str()))
                        .chain(s.step.scripts.iter().map(String::as_str))
                        .any(|v| v.contains(term))
                })
            {
                continue;
            }
            chosen.push((s, s.step.tier.tier.as_str().into(), false));
        }
        for (s, _, _) in &chosen {
            builds.extend(s.builds.iter().cloned());
            builds.extend(
                s.step
                    .job_providers
                    .iter()
                    .filter_map(|p| p.strip_prefix("build:"))
                    .map(String::from),
            );
        }
    }
    let chosen = chosen
        .into_iter()
        .map(|(s, why, always)| {
            let mut needs: BTreeSet<_> = s.step.needs.iter().cloned().collect();
            if opts.mode != Mode::Affected {
                for p in &s.step.job_providers {
                    if p.strip_prefix("build:").is_none_or(|a| builds.contains(a)) {
                        needs.insert(p.clone());
                    }
                }
            }
            for a in &s.builds {
                needs.insert(format!("build:{a}"));
                needs.insert(format!("install:{a}"));
            }
            for p in needs.clone() {
                if let Some(app) = p
                    .strip_prefix("build:")
                    .or_else(|| p.strip_prefix("sealtest:"))
                {
                    needs.insert(format!("install:{app}"));
                }
            }
            needs.retain(|p| {
                p.strip_prefix("build:")
                    .is_none_or(|app| builds.contains(app))
            });
            Chosen {
                step_id: s.step.id.clone(),
                why,
                always,
                needs: needs.into_iter().collect(),
            }
        })
        .collect();
    Ok(Selection {
        chosen,
        left,
        builds: builds.into_iter().collect(),
        unreached: plan.rigs.iter().filter(|s| s.distance.is_none()).count(),
        estimated_budget_seconds: spent,
        execution_status: "not-run-plan-only",
    })
}
