import { CONSUMABLE_NAMES, DEVICE_BY_ID, DEVICES } from './deviceCatalog';
import type { DeviceSpec } from './deviceCatalog';
import type { LabelDocument } from './types';

/**
 * Printer model profile: the catalog entry for the selected NIIMBOT model,
 * plus the document checks that depend on its printhead and resolution.
 */

/** localStorage slot for the selected printer model id. */
export const MODEL_STORAGE_KEY = 'niimbot.model';
/** D11 Pro (300 dpi, 12 mm): the default profile. */
export const DEFAULT_MODEL_ID = '10039';

export type WarningLevel = 'error' | 'warn' | 'info';

/** One document/model mismatch; `messageKey` is an i18n dictionary key. */
export interface Warning {
  level: WarningLevel;
  messageKey: string;
  params?: Record<string, string | number>;
}

export const MODEL_FEATURES = ['calibration', 'cutter', 'wifi', 'mqtt'] as const;
export type ModelFeature = (typeof MODEL_FEATURES)[number];

/** A DeviceSpec with the display helpers the editor needs. */
export interface ModelProfile {
  spec: DeviceSpec;
  /** Catalog name for display: underscores become spaces ("D11_Pro" → "D11 Pro"). */
  displayName: string;
  /** Settable width range in mm. */
  widthRange: [number, number];
  /** Widest settable label width in mm. */
  maxWidthMm: number;
  /** Consumable codes with their English catalog names. */
  consumables: Array<{ code: number; name: string }>;
  /** Capability badges in display order. */
  features: Array<{ id: ModelFeature; enabled: boolean }>;
}

/** Human-readable model name; unnamed catalog entries fall back to their id. */
export function modelDisplayName(spec: DeviceSpec): string {
  const name = spec.name.replace(/_/g, ' ').trim();
  return name || `Model ${spec.id}`;
}

/**
 * Widest printable label width in mm: widthSet[1], or the printhead width
 * when the catalog has no settable range. The label paper may be wider than
 * this (e.g. 14 mm paper on a 12 mm head); only this strip can be printed.
 */
export function printableWidthMm(spec: DeviceSpec): number {
  return spec.widthSet[1] > 0 ? spec.widthSet[1] : spec.maxPrintWidthMm;
}

/** Widest settable label width: the printable width of the model. */
export function effectiveMaxWidthMm(spec: DeviceSpec): number {
  return printableWidthMm(spec);
}

/** Settable width range in mm. */
export function widthRangeMm(spec: DeviceSpec): [number, number] {
  return spec.widthSet[1] > 0
    ? [spec.widthSet[0], spec.widthSet[1]]
    : [0, spec.maxPrintWidthMm];
}

/** Build the display profile for a DeviceSpec. */
export function modelProfile(spec: DeviceSpec): ModelProfile {
  return {
    spec,
    displayName: modelDisplayName(spec),
    widthRange: widthRangeMm(spec),
    maxWidthMm: effectiveMaxWidthMm(spec),
    consumables: spec.consumables.map((consumable) => ({
      code: consumable.code,
      name: CONSUMABLE_NAMES[consumable.code] ?? `Consumable ${consumable.code}`,
    })),
    features: MODEL_FEATURES.map((id) => ({ id, enabled: spec.features[id] })),
  };
}

/** Profile for a model id; unknown ids fall back to the default model. */
export function profileForModel(modelId: string): ModelProfile {
  return modelProfile(DEVICE_BY_ID[modelId] ?? DEVICE_BY_ID[DEFAULT_MODEL_ID]);
}

/** Every catalog device, sorted by display name (id breaks ties). */
export function sortedDevices(): DeviceSpec[] {
  return [...DEVICES].sort((a, b) => {
    const byName = modelDisplayName(a).localeCompare(modelDisplayName(b), 'en', {
      sensitivity: 'base',
    });
    return byName !== 0 ? byName : a.id.localeCompare(b.id);
  });
}

/** Keep a known model id, otherwise fall back to the default model. */
export function sanitizeModelId(value: unknown): string {
  return typeof value === 'string' && DEVICE_BY_ID[value] ? value : DEFAULT_MODEL_ID;
}

/** Read the selected model from localStorage (default when absent or invalid). */
export function readModelId(): string {
  try {
    return sanitizeModelId(localStorage.getItem(MODEL_STORAGE_KEY));
  } catch {
    // Storage can be unavailable (private mode); the default model still works.
    return DEFAULT_MODEL_ID;
  }
}

/** Persist the selected model; best-effort, like the other editor preferences. */
export function writeModelId(modelId: string): void {
  try {
    localStorage.setItem(MODEL_STORAGE_KEY, sanitizeModelId(modelId));
  } catch {
    // Storage can be unavailable (private mode); the in-memory model still works.
  }
}

/**
 * Check a document against a printer model.
 *
 * - width beyond the settable width → error (does not fit the printhead)
 * - width below the settable range → warn
 * - height beyond the maximum print length → error
 * - resolution differs from the printer → info (fixable in one click)
 */
export function validateDocument(doc: LabelDocument, spec: DeviceSpec): Warning[] {
  const warnings: Warning[] = [];
  const maxWidth = effectiveMaxWidthMm(spec);
  const [minWidth] = widthRangeMm(spec);

  if (doc.width_mm > maxWidth) {
    warnings.push({
      level: 'error',
      messageKey: 'model.warn.tooWide',
      params: { width: doc.width_mm, max: maxWidth },
    });
  } else if (doc.width_mm < minWidth) {
    warnings.push({
      level: 'warn',
      messageKey: 'model.warn.widthOutOfRange',
      params: { width: doc.width_mm, min: minWidth, max: maxWidth },
    });
  }

  if (doc.height_mm > spec.maxPrintHeightMm) {
    warnings.push({
      level: 'error',
      messageKey: 'model.warn.tooLong',
      params: { height: doc.height_mm, max: spec.maxPrintHeightMm },
    });
  }

  if (doc.dpi !== spec.dpi) {
    warnings.push({
      level: 'info',
      messageKey: 'model.warn.dpiMismatch',
      params: { dpi: doc.dpi, printerDpi: spec.dpi },
    });
  }

  return warnings;
}

/** Apply the model's resolution and clamp the width; height is untouched. */
export function applyModelDefaults(doc: LabelDocument, spec: DeviceSpec): LabelDocument {
  return {
    ...doc,
    dpi: spec.dpi,
    width_mm: Math.min(doc.width_mm, effectiveMaxWidthMm(spec)),
  };
}
