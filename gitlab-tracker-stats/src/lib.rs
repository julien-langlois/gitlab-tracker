//! *Internal crate of [gitlab-tracker](https://crates.io/crates/gitlab-tracker),
//! released with it under the same version: its API may change in any release.*
//!
//! Analytics and correlation engine for gitlab-tracker MR data.
//!
//! # Crate layout
//!
//! - [`snapshot`]    — [`MrStatsSnapshot`]: owned, borrow-free input DTO built by the orchestrator.
//! - [`db`]          — [`SqliteStatsDb`]: persistence layer (SQLite via sqlx).
//! - [`metrics`]     — pure functions computing per-MR durations and rates.
//! - [`aggregator`]  — time-window and milestone aggregations over a set of snapshots.
//! - [`calendar`]    — working time: weekends and the team's public holidays left out.
//! - [`spread`]      — confidence intervals of medians, and groups' spreads.
//! - [`correlation`] — Spearman rank correlation between pairs of metrics.
//! - [`groups`]      — two groups' times to merge compared (Mann-Whitney).
//! - [`dora`]        — the four DORA measures month by month, for the Delivery trend.
//! - [`promotion`]   — promotion lead time: merge → arrival on the other tracked branches.
//! - [`series`]      — the window's figures period by period, for the lines under them.
//! - [`report`]      — [`StatReport`]: final output, serialisable to JSON or CSV.
//!
//! # Design constraints
//! - **No dependency** on `ratatui`, `crossterm`, or any TUI crate.
//! - Depends on `gitlab-tracker-core` only for the plugin contracts (project settings
//!   and shortcut registration), never on the binary.
//! - All public types implement `serde::{Serialize, Deserialize}` for JSON/CSV output.

pub mod aggregator;
pub mod backtest;
pub mod calendar;
pub mod correlation;
pub mod db;
pub mod dora;
pub mod flow;
pub mod groups;
pub mod metrics;
pub mod poisson;
pub mod promotion;
pub mod quality;
pub mod report;
pub mod series;
pub mod settings;
pub mod shortcuts;
pub mod snapshot;
pub mod spread;

pub use aggregator::{AggregatedStats, MrSizeBucketStats, QueryFilter, TimeWindow};
pub use backtest::{Backtest, BacktestFigure, BacktestKind};
pub use calendar::WorkCalendar;
pub use correlation::{
    CorrelationPoint, CorrelationReading, CorrelationResult, CorrelationStrength, MetricPair,
};
pub use db::{Deployment, SqliteStatsDb, StatsError};
pub use dora::DoraMonth;
pub use flow::FlowPoint;
pub use groups::{GroupComparison, GroupKind};
pub use metrics::PerMrMetrics;
pub use poisson::{
    AnomalySeverity, AnomalySignal, PoissonInsights, QueueInsight, QueueStatus, ThroughputForecast,
};
pub use promotion::{ArrivalKind, BranchArrival, PromotionLeadTime};
pub use quality::{Quality, Reverted};
pub use report::StatReport;
pub use series::{BranchSeries, SeriesStep, StatPeriod, StatSeries};
pub use snapshot::{MrStatsSnapshot, SnapshotTrigger};
pub use spread::Spread;
