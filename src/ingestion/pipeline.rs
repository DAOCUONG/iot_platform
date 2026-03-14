// Ingestion pipeline - orchestrates event processing

use crate::error::Result;
use crate::models::{CanonicalEvent, DataQuality};
use crate::storage::{Wal, TimeSeriesStore};
use std::sync::Arc;
use tracing::debug;

/// Pipeline state
pub struct PipelineState {
    pub events_processed: u64,
    pub events_rejected: u64,
    pub events_duplicated: u64,
    pub last_error: Option<String>,
}

impl Default for PipelineState {
    fn default() -> Self {
        Self {
            events_processed: 0,
            events_rejected: 0,
            events_duplicated: 0,
            last_error: None,
        }
    }
}

/// Pipeline stages
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum PipelineStage {
    Validation,
    WalWrite,
    Deduplication,
    RuleEngine,
    QualityCheck,
    TimeSeriesStore,
    Complete,
}

/// The main ingestion pipeline
pub struct IngestionPipeline {
    wal: Arc<Wal>,
    timeseries: Arc<TimeSeriesStore>,
    events_processed: Arc<std::sync::atomic::AtomicU64>,
    events_rejected: Arc<std::sync::atomic::AtomicU64>,
    events_duplicated: Arc<std::sync::atomic::AtomicU64>,
}

impl IngestionPipeline {
    /// Create a new ingestion pipeline
    pub fn new(wal: Arc<Wal>, timeseries: Arc<TimeSeriesStore>) -> Self {
        Self {
            wal,
            timeseries,
            events_processed: Arc::new(std::sync::atomic::AtomicU64::new(0)),
            events_rejected: Arc::new(std::sync::atomic::AtomicU64::new(0)),
            events_duplicated: Arc::new(std::sync::atomic::AtomicU64::new(0)),
        }
    }

    /// Process an event through the pipeline (blocking)
    pub fn process(&self, event: CanonicalEvent) -> Result<PipelineStage> {
        // Stage 1: Schema validation
        self.validate(&event)?;

        // Stage 2: Check for duplicates (deduplication)
        if self.wal.is_duplicate(&event)? {
            self.events_duplicated.fetch_add(1, std::sync::atomic::Ordering::SeqCst);
            return Ok(PipelineStage::Deduplication);
        }

        // Stage 3: Write to WAL
        self.wal.write(&event)?;

        // Stage 4: Rule engine (async - just record that we triggered it)
        debug!("Triggering rule engine for event {}", event.id);

        // Stage 5: Quality check
        if event.quality == DataQuality::Bad {
            debug!("Bad quality event: {}", event.id);
            // Still store it, but mark as bad quality
        }

        // Stage 6: Write to time-series store
        self.timeseries.write(&[event])?;

        // Update state
        self.events_processed.fetch_add(1, std::sync::atomic::Ordering::SeqCst);

        Ok(PipelineStage::Complete)
    }

    /// Process a batch of events (blocking)
    pub fn process_batch(&self, events: Vec<CanonicalEvent>) -> Result<BatchResult> {
        let mut processed = 0;
        let mut rejected = 0;
        let mut duplicated = 0;

        for event in events {
            match self.process(event) {
                Ok(stage) => {
                    match stage {
                        PipelineStage::Deduplication => duplicated += 1,
                        PipelineStage::Complete => processed += 1,
                        _ => {}
                    }
                }
                Err(e) => {
                    rejected += 1;
                    debug!("Event rejected: {}", e);
                }
            }
        }

        Ok(BatchResult {
            processed,
            rejected,
            duplicated,
        })
    }

    /// Validate event schema
    fn validate(&self, event: &CanonicalEvent) -> Result<()> {
        // Check required fields
        if event.capability.is_empty() {
            return Err(crate::error::Error::InvalidEvent("Empty capability".to_string()));
        }

        // Validate value type consistency
        match &event.value {
            crate::models::EventValue::Float(f) => {
                if f.is_nan() || f.is_infinite() {
                    return Err(crate::error::Error::InvalidEvent("Invalid float value".to_string()));
                }
            }
            _ => {}
        }

        Ok(())
    }

    /// Get pipeline state
    pub fn state(&self) -> PipelineState {
        PipelineState {
            events_processed: self.events_processed.load(std::sync::atomic::Ordering::SeqCst),
            events_rejected: self.events_rejected.load(std::sync::atomic::Ordering::SeqCst),
            events_duplicated: self.events_duplicated.load(std::sync::atomic::Ordering::SeqCst),
            last_error: None,
        }
    }

    /// Run cleanup tasks (dedup cleanup)
    pub fn cleanup(&self) -> Result<()> {
        // Clean up expired dedup entries
        self.wal.cleanup_dedup()?;
        Ok(())
    }
}

#[derive(Debug, Clone)]
pub struct BatchResult {
    pub processed: usize,
    pub rejected: usize,
    pub duplicated: usize,
}

/// Build an ingestion pipeline from configuration
pub fn build_pipeline(wal_path: &str, timeseries_path: &str) -> Result<IngestionPipeline> {
    let wal = Wal::new(std::path::Path::new(wal_path))?;
    let timeseries = TimeSeriesStore::new(std::path::Path::new(timeseries_path))?;

    Ok(IngestionPipeline::new(
        Arc::new(wal),
        Arc::new(timeseries),
    ))
}