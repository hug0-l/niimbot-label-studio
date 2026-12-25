import { CONSUMABLE_NAMES, DEVICE_BY_ID, DEVICES } from './deviceCatalog';
import type { DeviceSpec } from './deviceCatalog';
import { quarterTurn, round2 } from './document';
import { normalizeRotation } from './rotation';
import type { Rotation } from './rotation';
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

/** Axis convention of a printer model (from the catalog `printDirection`). */
export interface AxisProfile {
  /** Normalised catalog print direction (0/90/180/270). */
  printDirection: Rotation;
  /**
   * True for wide-head models (`printDirection` 0/180, e.g. B21, B3S, B1):
   * the canvas x axis runs across the print head and y along the label, with
   * no print rotation. Narrow-roll models (90/270, e.g. D11 Pro) use the
   * landscape canvas (length on x, printable strip on y) and a 90 degree turn.
   */
  wideHead: boolean;
  /** Default print rotation for a new label on this model. */
  defaultRotation: Rotation;
}

/** Derive the axis convention of a model from its catalog print direction. */
export function axisProfile(spec: DeviceSpec): AxisProfile {
  const printDirection = normalizeRotation(spec.printDirection ?? 90);
  return {
    printDirection,
    wideHead: printDirection % 180 === 0,
    defaultRotation: printDirection,
  };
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
 * The print head spans the label's short side: with a quarter-turn
 * `print_rotation` the checked width is the document height.
 *
 * - printable width beyond the settable width → error (does not fit the printhead)
 * - printable width below the settable range → warn
 * - length beyond the maximum print length → error
 * - resolution differs from the printer → info (fixable in one click)
 */
export function validateDocument(doc: LabelDocument, spec: DeviceSpec): Warning[] {
  const warnings: Warning[] = [];
  const maxWidth = effectiveMaxWidthMm(spec);
  const [minWidth] = widthRangeMm(spec);
  const turned = quarterTurn(doc.print_rotation) % 180 !== 0;
  const acrossMm = turned ? doc.height_mm : doc.width_mm;
  const alongMm = turned ? doc.width_mm : doc.height_mm;

  if (acrossMm > maxWidth) {
    warnings.push({
      level: 'error',
      messageKey: 'model.warn.tooWide',
      params: { width: acrossMm, max: maxWidth },
    });
  } else if (acrossMm < minWidth) {
    warnings.push({
      level: 'warn',
      messageKey: 'model.warn.widthOutOfRange',
      params: { width: acrossMm, min: minWidth, max: maxWidth },
    });
  }

  if (alongMm > spec.maxPrintHeightMm) {
    warnings.push({
      level: 'error',
      messageKey: 'model.warn.tooLong',
      params: { height: alongMm, max: spec.maxPrintHeightMm },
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

/**
 * Apply the model's resolution and put the document in the model's physical
 * label orientation (see [`axisProfile`]):
 *
 * * narrow-roll models (printDirection 90/270): length on x, printable strip
 *   on y, 90 degree print rotation;
 * * wide-head models (printDirection 0/180): printable width across the head
 *   on x, length on y, no print rotation.
 *
 * The current length (the longer side) is kept; a document without a usable
 * size falls back to 40 mm.
 */
export function applyModelDefaults(doc: LabelDocument, spec: DeviceSpec): LabelDocument {
  const axis = axisProfile(spec);
  const printable = round2(printableWidthMm(spec));
  const length = Math.max(doc.width_mm, doc.height_mm);
  const lengthMm = round2(Number.isFinite(length) && length > 0 ? length : 40);
  if (axis.wideHead) {
    return {
      ...doc,
      dpi: spec.dpi,
      width_mm: printable,
      height_mm: lengthMm,
      print_rotation: axis.defaultRotation,
    };
  }
  return {
    ...doc,
    dpi: spec.dpi,
    width_mm: lengthMm,
    height_mm: printable,
    print_rotation: axis.defaultRotation,
  };
}
