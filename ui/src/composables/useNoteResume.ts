export interface NotePosition {
  rev: string;
  cursor: number;
  scrollTop: number;
}

export interface PersistedNoteResume extends NotePosition {
  id: string;
}

const STORAGE_PREFIX = 'yunxia:notes:last:';

export function loadPersistedNoteResume(bucket: string): PersistedNoteResume | null {
  if (!bucket) return null;
  try {
    const raw = window.localStorage.getItem(`${STORAGE_PREFIX}${bucket}`);
    if (!raw) return null;
    const p = JSON.parse(raw) as Partial<PersistedNoteResume> | null;
    if (!p || typeof p !== 'object' || typeof p.id !== 'string' || !p.id || typeof p.rev !== 'string') {
      return null;
    }
    return {
      id: p.id,
      rev: p.rev,
      cursor: typeof p.cursor === 'number' && Number.isFinite(p.cursor) && p.cursor >= 0 ? Math.floor(p.cursor) : 0,
      scrollTop: typeof p.scrollTop === 'number' && Number.isFinite(p.scrollTop) && p.scrollTop >= 0 ? Math.floor(p.scrollTop) : 0
    };
  } catch {
    return null;
  }
}

export function savePersistedNoteResume(bucket: string, record: PersistedNoteResume): void {
  if (!bucket || !record.id) return;
  try {
    window.localStorage.setItem(`${STORAGE_PREFIX}${bucket}`, JSON.stringify(record));
  } catch {
    // Ignore storage quota or privacy mode errors
  }
}
