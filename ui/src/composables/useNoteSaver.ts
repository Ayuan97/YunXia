import { ref } from 'vue';
import { notesApi } from '../api/notes';
import { formatError } from '../utils/format';
import type { Note } from '../types/notes';

export interface NoteSaverOptions {
  delayMs?: number;
  getBucket: () => string;
  getDraft: () => Note | null;
  onSaved: (saved: Note, stillDirty: boolean) => void;
  onError?: (message: string) => void;
}

export function useNoteSaver(options: NoteSaverOptions) {
  const delayMs = options.delayMs ?? 400;
  const saving = ref(false);
  const dirty = ref(false);
  const saveError = ref('');
  const lastSavedAt = ref('');

  let timer: number | undefined;
  let inFlight: Promise<boolean> | null = null;
  let pendingResave = false;
  let generation = 0;

  function clearTimer() {
    if (timer !== undefined) {
      window.clearTimeout(timer);
      timer = undefined;
    }
  }

  function reset() {
    clearTimer();
    generation += 1;
    pendingResave = false;
    dirty.value = false;
    saving.value = false;
    saveError.value = '';
  }

  async function executeLoop(runGen: number): Promise<boolean> {
    saving.value = true;
    saveError.value = '';

    try {
      while (runGen === generation) {
        pendingResave = false;
        const bucket = options.getBucket();
        const draft = options.getDraft();
        if (!bucket || !draft) {
          dirty.value = false;
          return true;
        }

        const payload: Note = {
          ...draft,
          links: draft.links.map((l) => ({ kind: l.kind, path: l.path, name: l.name }))
        };

        const saved = await notesApi.save(bucket, payload);
        if (runGen !== generation) {
          return true;
        }

        const hasMore = pendingResave;
        lastSavedAt.value = saved.modified || new Date().toISOString();
        options.onSaved(saved, hasMore);

        if (!hasMore) {
          dirty.value = false;
          return true;
        }
      }
      return true;
    } catch (err) {
      if (runGen === generation) {
        const msg = formatError(err);
        saveError.value = msg;
        dirty.value = true;
        options.onError?.(msg);
      }
      return false;
    } finally {
      if (runGen === generation) {
        saving.value = false;
      }
    }
  }

  function startSave(): Promise<boolean> {
    clearTimer();
    if (inFlight) {
      pendingResave = true;
      return inFlight;
    }
    const runGen = generation;
    const p = executeLoop(runGen).finally(() => {
      if (inFlight === p) {
        inFlight = null;
      }
    });
    inFlight = p;
    return p;
  }

  function scheduleSave() {
    dirty.value = true;
    saveError.value = '';
    if (inFlight) {
      pendingResave = true;
      clearTimer();
      return;
    }
    if (timer !== undefined) {
      return;
    }
    timer = window.setTimeout(() => {
      timer = undefined;
      void startSave();
    }, delayMs);
  }

  async function flush(): Promise<boolean> {
    clearTimer();
    if (inFlight) {
      const ok = await inFlight;
      if (!ok) return false;
      if (dirty.value) {
        return startSave();
      }
      return true;
    }
    if (!dirty.value) {
      return true;
    }
    return startSave();
  }

  async function saveNow(): Promise<boolean> {
    dirty.value = true;
    return flush();
  }

  return {
    saving,
    dirty,
    saveError,
    lastSavedAt,
    scheduleSave,
    flush,
    saveNow,
    reset
  };
}
