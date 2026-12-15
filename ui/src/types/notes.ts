export type NoteLinkKind = 'file' | 'folder' | 'project';

export interface NoteLink {
  kind: NoteLinkKind;
  path: string;
  name: string;
}

export interface Note {
  id: string;
  rev: string;
  title: string;
  body: string;
  tag: string;
  pinned: boolean;
  links: NoteLink[];
  deleted: boolean;
  modified: string;
  device: string;
  pending: boolean;
  conflict: boolean;
}

export interface NoteProjectItem extends NoteLink {
  kind: 'project';
  local: string;
}

export interface NotesListResult {
  notes: Note[];
  error: string;
  shortcut: boolean;
}

export interface NoteIntent {
  seq: number;
  action: 'create' | 'filter';
  link: NoteLink;
}

export function noteKey(note: Pick<Note, 'id' | 'rev'>): string {
  return `${note.id}::${note.rev}`;
}

export function sanitizeNoteLink(link: NoteLink): NoteLink {
  return {
    kind: link.kind,
    path: link.path,
    name: link.name
  };
}

export function sanitizeNoteLinks(links: NoteLink[]): NoteLink[] {
  const seen = new Set<string>();
  const out: NoteLink[] = [];
  for (const item of links) {
    if (!item || !item.path) continue;
    const key = `${item.kind}:${item.path}`;
    if (seen.has(key)) continue;
    seen.add(key);
    out.push(sanitizeNoteLink(item));
  }
  return out;
}

export function createEmptyNote(initialLinks: NoteLink[] = []): Note {
  return {
    id: '',
    rev: '',
    title: '',
    body: '',
    tag: '',
    pinned: false,
    links: sanitizeNoteLinks(initialLinks),
    deleted: false,
    modified: new Date().toISOString(),
    device: '',
    pending: false,
    conflict: false
  };
}
