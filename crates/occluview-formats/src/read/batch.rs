//! Batched file reading with parallel parsing and memory admission.

use std::collections::VecDeque;
use std::path::PathBuf;

use rayon::prelude::*;

use occluview_core::{Scene, SceneMesh};

use super::stl;
use super::{
    FileBytes, IMPORT_BATCH_BUDGET_BYTES, IMPORT_PARALLELISM, MAX_IMPORT_BYTES,
    read_file_bytes_with_limit,
};
use crate::dispatch::{LoadedMesh, dispatch_by_kind_loaded_admitted, probe_kind};
use crate::error::FormatError;
use crate::probe::FormatKind;
use crate::support::companions::{Companion, LocateKind, locate};
use crate::support::memory::{
    check_estimate, estimate_file_peak_bytes, scene_import_memory_budget_bytes,
};
use crate::units::policy_for;

type PathResult<T> = Result<T, (PathBuf, FormatError)>;

struct AdmittedInput {
    path: PathBuf,
    bytes: FileBytes,
    kind: FormatKind,
    companion: Companion,
}

fn import_batches(sizes: &[u64], budget: u64, parallelism: usize) -> Vec<std::ops::Range<usize>> {
    let parallelism = parallelism.max(1);
    let mut batches = Vec::new();
    let mut start = 0;
    let mut bytes = 0_u64;
    for (index, size) in sizes.iter().enumerate() {
        let is_first = index == start;
        let full = index - start >= parallelism;
        let over_budget = !is_first && bytes.saturating_add(*size) > budget;
        if full || over_budget {
            batches.push(start..index);
            start = index;
            bytes = 0;
        }
        bytes = bytes.saturating_add(*size);
    }
    if start < sizes.len() {
        batches.push(start..sizes.len());
    }
    batches
}

/// Read multiple files into a [`Scene`] in the order given.
///
/// # Errors
/// Returns the failing path with the [`FormatError`] that stopped the import.
pub fn read_files(paths: &[PathBuf]) -> Result<Scene, (PathBuf, FormatError)> {
    read_files_with_memory_budget(paths, 0)
}

/// Read multiple files into a scene in the order given, also returning each file's detected
/// format in the same order; `formats[i]` describes `scene.meshes()[i]`.
///
/// # Errors
/// Returns the failing path with the [`FormatError`] that stopped the import.
pub fn read_files_with_formats(
    paths: &[PathBuf],
) -> Result<(Scene, Vec<FormatKind>), (PathBuf, FormatError)> {
    read_files_internal(paths, 0)
}

/// Read files into a scene in the order given, reserving `retained_scene_bytes` for caller layers.
///
/// # Errors
/// Returns the failing path with a [`FormatError`] when a file cannot be read or admitted.
pub fn read_files_with_memory_budget(
    paths: &[PathBuf],
    retained_scene_bytes: u64,
) -> Result<Scene, (PathBuf, FormatError)> {
    read_files_internal(paths, retained_scene_bytes).map(|(scene, _)| scene)
}

fn read_files_internal(
    paths: &[PathBuf],
    retained_scene_bytes: u64,
) -> Result<(Scene, Vec<FormatKind>), (PathBuf, FormatError)> {
    let mut scene = Scene::new();
    let mut formats = Vec::with_capacity(paths.len());
    let Some(first_path) = paths.first() else {
        return Ok((scene, formats));
    };
    check_estimate(retained_scene_bytes).map_err(|error| (first_path.clone(), error))?;

    let batches = import_batches(
        &file_sizes(paths),
        IMPORT_BATCH_BUDGET_BYTES,
        IMPORT_PARALLELISM,
    );
    let mut pending = VecDeque::from(one_by_one_when_oversized(
        batches,
        paths,
        retained_scene_bytes,
    ));
    while let Some(batch) = pending.pop_front() {
        let current_scene_bytes =
            retained_scene_bytes.saturating_add(scene.estimated_memory_bytes());
        if current_scene_bytes > scene_import_memory_budget_bytes() {
            return Err((
                paths[batch.start].clone(),
                FormatError::MemoryBudgetExceeded {
                    estimated_bytes: current_scene_bytes,
                    limit: scene_import_memory_budget_bytes(),
                },
            ));
        }
        let batch_paths = &paths[batch.clone()];
        if let [path] = batch_paths
            && let Some(count) = stl::welded::oversized(path, current_scene_bytes, MAX_IMPORT_BYTES)
        {
            let mesh = stl::welded::read(path, count, current_scene_bytes)
                .map_err(|error| (path.clone(), error))?;
            formats.push(FormatKind::Stl);
            scene.add(SceneMesh::new(mesh).with_import_units(policy_for(FormatKind::Stl)));
            continue;
        }
        let admitted = match read_batch_inputs(batch_paths, current_scene_bytes)
            .and_then(|inputs| admit_batch(inputs, current_scene_bytes))
        {
            Ok(admitted) => admitted,
            // Too much to hold at once is not too much to open: read one file at a time, as
            // separate opens would, so a later large file can be read welded.
            Err((_, FormatError::MemoryBudgetExceeded { .. })) if batch.len() > 1 => {
                for index in batch.rev() {
                    pending.push_front(index..index + 1);
                }
                continue;
            }
            Err(refused) => return Err(refused),
        };
        let meshes = parse_batch(admitted);
        for result in meshes {
            let loaded = result?;
            formats.push(loaded.kind);
            scene.add(
                SceneMesh::new(loaded.mesh)
                    .with_import_units(loaded.units)
                    .with_ignored_material_color(loaded.material_color_ignored),
            );
        }
    }
    let final_estimate = retained_scene_bytes.saturating_add(scene.estimated_memory_bytes());
    check_estimate(final_estimate).map_err(|error| (first_path.clone(), error))?;
    Ok((scene, formats))
}

/// A file read welded is loaded alone; the other batches stay as they are.
fn one_by_one_when_oversized(
    batches: Vec<std::ops::Range<usize>>,
    paths: &[PathBuf],
    reserved_bytes: u64,
) -> Vec<std::ops::Range<usize>> {
    batches
        .into_iter()
        .flat_map(|batch| {
            let split = paths[batch.clone()].iter().any(|path| {
                stl::welded::oversized(path, reserved_bytes, MAX_IMPORT_BYTES).is_some()
            });
            if split {
                batch.map(|index| index..index + 1).collect()
            } else {
                vec![batch]
            }
        })
        .collect()
}

fn file_sizes(paths: &[PathBuf]) -> Vec<u64> {
    paths
        .iter()
        .map(|path| {
            std::fs::metadata(path)
                .map_or(0, |metadata| metadata.len())
                .min(MAX_IMPORT_BYTES)
        })
        .collect()
}

fn read_batch_inputs(
    paths: &[PathBuf],
    current_scene_bytes: u64,
) -> PathResult<Vec<(PathBuf, FileBytes)>> {
    let mut inputs = Vec::with_capacity(paths.len());
    let mut raw_bytes = 0_u64;
    for path in paths {
        let file_size = std::fs::metadata(path)
            .map_err(FormatError::Io)
            .map(|metadata| metadata.len())
            .map_err(|error| (path.clone(), error))?;
        if file_size > MAX_IMPORT_BYTES {
            return Err((
                path.clone(),
                FormatError::TooLarge {
                    bytes: file_size,
                    limit: MAX_IMPORT_BYTES,
                },
            ));
        }
        let raw_limit = scene_import_memory_budget_bytes()
            .saturating_sub(current_scene_bytes)
            .saturating_sub(raw_bytes)
            .min(MAX_IMPORT_BYTES);
        if file_size > raw_limit {
            return Err((
                path.clone(),
                memory_budget_error(
                    current_scene_bytes
                        .saturating_add(raw_bytes)
                        .saturating_add(file_size),
                ),
            ));
        }
        let file_bytes = read_file_bytes_with_limit(path, raw_limit).map_err(|error| {
            if matches!(error, FormatError::TooLarge { limit, .. } if limit < MAX_IMPORT_BYTES) {
                let estimated_bytes = current_scene_bytes
                    .saturating_add(raw_bytes)
                    .saturating_add(raw_limit.saturating_add(1));
                (path.clone(), memory_budget_error(estimated_bytes))
            } else {
                (path.clone(), error)
            }
        })?;
        raw_bytes = raw_bytes
            .saturating_add(u64::try_from(file_bytes.as_slice().len()).unwrap_or(u64::MAX));
        inputs.push((path.clone(), file_bytes));
    }
    Ok(inputs)
}

fn admit_batch(
    inputs: Vec<(PathBuf, FileBytes)>,
    current_scene_bytes: u64,
) -> PathResult<Vec<AdmittedInput>> {
    let raw_batch_bytes = inputs.iter().fold(0_u64, |total, (_, bytes)| {
        total.saturating_add(u64::try_from(bytes.as_slice().len()).unwrap_or(u64::MAX))
    });
    let mut admitted = Vec::with_capacity(inputs.len());
    let mut estimated_batch_bytes = 0_u64;
    for (path, bytes) in inputs {
        let kind = probe_kind(bytes.extension(), bytes.as_slice())
            .map_err(|error| (path.clone(), error))?;
        let companion = locate(&path, LocateKind::for_kind(kind), bytes.as_slice())
            .map_err(|error| (path.clone(), error))?;
        let input_bytes = u64::try_from(bytes.as_slice().len()).unwrap_or(u64::MAX);
        let reserved_bytes =
            current_scene_bytes.saturating_add(raw_batch_bytes.saturating_sub(input_bytes));
        let estimate = estimate_file_peak_bytes(kind, bytes.as_slice(), reserved_bytes)
            .map_err(|error| (path.clone(), error))?
            .saturating_add(crate::support::memory::estimate_companion_peak_bytes(
                companion.image.is_some(),
            ));
        estimated_batch_bytes = estimated_batch_bytes.saturating_add(estimate);
        // Checked per file, so the refusal names the one that went past the budget.
        check_estimate(current_scene_bytes.saturating_add(estimated_batch_bytes))
            .map_err(|error| (path.clone(), error))?;
        admitted.push(AdmittedInput {
            path,
            bytes,
            kind,
            companion,
        });
    }
    Ok(admitted)
}

fn parse_batch(admitted: Vec<AdmittedInput>) -> Vec<PathResult<LoadedMesh>> {
    admitted
        .into_par_iter()
        .map(|input| {
            let atlas = input
                .companion
                .image
                .as_deref()
                .and_then(crate::support::companions::load);
            let mut loaded = dispatch_by_kind_loaded_admitted(
                input.kind,
                input.bytes.as_slice(),
                crate::MeshShading::Reconstructed,
                atlas.is_some(),
            )
            .map_err(|error| (input.path.clone(), error))?;
            crate::support::companions::attach(&mut loaded.mesh, atlas);
            loaded.material_color_ignored = input.companion.material_color_ignored;
            Ok(loaded)
        })
        .collect()
}

fn memory_budget_error(estimated_bytes: u64) -> FormatError {
    FormatError::MemoryBudgetExceeded {
        estimated_bytes,
        limit: scene_import_memory_budget_bytes(),
    }
}

#[cfg(test)]
mod tests;
