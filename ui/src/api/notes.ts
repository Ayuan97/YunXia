import { invoke } from '@tauri-apps/api/core';
import { listen, type UnlistenFn } from '@tauri-apps/api/event';
import {
  sanitizeNoteLinks,
  type Note,
  type NoteProjectItem,
  type NotesListResult
} from '../types/notes';
import type { Entry } from '../types';

function callNotesRpc<T>(
  op: string,
  storeId: string,
  extra: Record<string, unknown> = {}
): Promise<T> {
  return invoke<T>('rpc', {
    method: 'notes',
    params: {
      op,
      storeId,
      ...extra
    }
  });
}

function sanitizeNotePayload(note: Note): Note {
  return {
    id: note.id || '',
    rev: note.rev || '',
    title: note.title || '',
    body: note.body || '',
    tag: note.tag || '',
    pinned: Boolean(note.pinned),
    links: sanitizeNoteLinks(Array.isArray(note.links) ? note.links : []),
    deleted: Boolean(note.deleted),
    modified: note.modified || new Date().toISOString(),
    device: note.device || '',
    pending: Boolean(note.pending),
    conflict: Boolean(note.conflict)
  };
}

export const notesApi = {
  list(bucket: string): Promise<NotesListResult> {
    return callNotesRpc<NotesListResult>('list', bucket);
  },

  save(bucket: string, note: Note): Promise<Note> {
    return callNotesRpc<Note>('save', bucket, { note: sanitizeNotePayload(note) });
  },

  restore(bucket: string, note: Note): Promise<Note> {
    return callNotesRpc<Note>('restore', bucket, { note: sanitizeNotePayload(note) });
  },

  history(bucket: string, id: string): Promise<Note[]> {
    return callNotesRpc<Note[]>('history', bucket, { id });
  },

  resolve(bucket: string, note: Note): Promise<Note> {
    return callNotesRpc<Note>('resolve', bucket, { note: sanitizeNotePayload(note) });
  },

  image(bucket: string, data: string): Promise<string> {
    return callNotesRpc<string>('image', bucket, { data });
  },

  readImage(bucket: string, hash: string): Promise<string> {
    return callNotesRpc<string>('readImage', bucket, { hash });
  },

  projects(bucket: string): Promise<NoteProjectItem[]> {
    return callNotesRpc<NoteProjectItem[]>('projects', bucket);
  },

  entry(bucket: string, path: string): Promise<Entry | null> {
    return callNotesRpc<Entry | null>('entry', bucket, { path });
  },

  finishQuick(bucket: string): Promise<boolean> {
    return callNotesRpc<boolean>('finishQuick', bucket);
  }
};

export function onNotesChanged(handler: (bucket: string) => void): Promise<UnlistenFn> {
  return listen<string>('notes-changed', (event) => {
    handler(typeof event.payload === 'string' ? event.payload : '');
  });
}

export function onQuickClose(handler: () => void): Promise<UnlistenFn> {
  return listen('quick-close', () => {
    handler();
  });
}

export function onQuickFocus(handler: () => void): Promise<UnlistenFn> {
  return listen('quick-focus', () => {
    handler();
  });
}
