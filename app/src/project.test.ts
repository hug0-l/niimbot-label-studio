import { describe, expect, it } from 'vitest';
import { createStarterDocument, serializeDocument } from './document';
import type { EditorStateMap } from './editorState';
import { sanitizePaperForm } from './paper';
import {
  buildProjectFile,
  parseProjectFile,
  projectFileName,
  projectNameFromFile,
  PROJECT_EXTENSION,
} from './project';

function sampleProject() {
  const doc = createStarterDocument();
  const ids = doc.elements.map((el) => el.id);
  const editorState: EditorStateMap = {
    [ids[0]]: { name: 'Title', hidden: true },
    [ids[1]]: { locked: true },
  };
  const project = buildProjectFile(
    doc,
    editorState,
    { selectedId: ids[2], activeTab: 'layers', zoom: 1.75, modelId: '20' },
    {
      name: 'round-trip',
      created: '2026-01-01T00:00:00.000Z',
      modified: '2026-01-02T00:00:00.000Z',
    },
  );
  return { doc, ids, editorState, project };
}

describe('project file', () => {
  it('round-trips the document, layer names, hidden/locked and selection', () => {
    const { ids, project } = sampleProject();
    const loaded = parseProjectFile(JSON.parse(JSON.stringify(project)));

    // The project document is exactly the Save JSON export.
    expect(loaded.document.version).toBe(1);
    expect(serializeDocument(loaded.document)).toEqual(project.document);
    // Element ids are restored from the editorState id table.
    expect(loaded.document.elements.map((el) => el.id)).toEqual(ids);
    expect(loaded.editorState[ids[0]]).toEqual({ name: 'Title', hidden: true });
    expect(loaded.editorState[ids[1]]).toEqual({ locked: true });
    expect(loaded.editorState[ids[2]]).toBeUndefined();
    expect(loaded.ui).toEqual({
      selectedId: ids[2],
      activeTab: 'layers',
      zoom: 1.75,
      modelId: '20',
    });
    expect(loaded.meta).toEqual(project.meta);
  });

  it('defaults the printer model for old or invalid projects', () => {
    const { project } = sampleProject();
    const legacy = parseProjectFile({
      ...project,
      ui: { selectedId: null, activeTab: 'element', zoom: 1 },
    });
    expect(legacy.ui.modelId).toBe('10039');

    const invalid = parseProjectFile({
      ...project,
      ui: { ...project.ui, modelId: 'not-a-model' },
    });
    expect(invalid.ui.modelId).toBe('10039');
  });

  it('never leaks editor-only state into the document', () => {
    const { project } = sampleProject();
    for (const element of project.document.elements) {
      expect(element).not.toHaveProperty('id');
      expect(element).not.toHaveProperty('name');
      expect(element).not.toHaveProperty('hidden');
      expect(element).not.toHaveProperty('locked');
    }
    expect(project.document).toEqual(
      serializeDocument(parseProjectFile(project).document),
    );
  });

  it('rejects unsupported versions and malformed documents', () => {
    const { project } = sampleProject();
    expect(() => parseProjectFile({ ...project, version: 2 })).toThrow(/version/i);
    expect(() => parseProjectFile({ version: 1 })).toThrow(/label document/i);
    expect(() => parseProjectFile(null)).toThrow(/JSON object/i);
    expect(() => parseProjectFile({ ...project, editorState: [] })).toThrow(/editor state/i);
  });

  it('drops invalid editor state and clamps ui values', () => {
    const { project, ids } = sampleProject();
    const loaded = parseProjectFile({
      ...project,
      editorState: { [ids[0]]: { name: 42, hidden: 'yes', locked: true } },
      ui: { selectedId: 'missing', activeTab: 'nope', zoom: 99 },
    });
    expect(loaded.editorState[ids[0]]).toEqual({ locked: true });
    expect(loaded.ui).toEqual({
      selectedId: null,
      activeTab: 'element',
      zoom: 4,
      modelId: '10039',
    });
  });

  it('round-trips the paper form and ignores unknown values', () => {
    const { project, doc, editorState } = sampleProject();
    const built = buildProjectFile(
      doc,
      editorState,
      { ...project.ui, paperType: 'black' },
      project.meta,
    );
    expect(built.ui.paperType).toBe('black');
    expect(parseProjectFile(JSON.parse(JSON.stringify(built))).ui.paperType).toBe('black');

    // Gap is the default but is still written when explicitly selected.
    const gap = buildProjectFile(
      doc,
      editorState,
      { ...project.ui, paperType: 'gap' },
      project.meta,
    );
    expect(parseProjectFile(gap).ui.paperType).toBe('gap');

    // Unknown values are dropped; consumers default to gap.
    const invalid = parseProjectFile({ ...project, ui: { ...project.ui, paperType: 'bogus' } });
    expect(invalid.ui.paperType).toBeUndefined();
    expect(sanitizePaperForm(invalid.ui.paperType)).toBe('gap');
  });

  it('round-trips the print rotation through the project file', () => {
    const { doc, editorState, project } = sampleProject();
    const built = buildProjectFile(
      { ...doc, print_rotation: 270 },
      editorState,
      project.ui,
      project.meta,
    );
    expect(built.document.print_rotation).toBe(270);
    const loaded = parseProjectFile(JSON.parse(JSON.stringify(built)));
    expect(loaded.document.print_rotation).toBe(270);
    expect(serializeDocument(loaded.document)).toEqual(built.document);
  });

  it('derives project file names', () => {
    const meta = { name: 'my label', created: '', modified: '' };
    expect(projectFileName(meta)).toBe(`my label.${PROJECT_EXTENSION}`);
    expect(projectNameFromFile(`C:\\labels\\my label.${PROJECT_EXTENSION}`)).toBe('my label');
    expect(projectFileName({ ...meta, name: '' })).toBe(`label.${PROJECT_EXTENSION}`);
  });
});
