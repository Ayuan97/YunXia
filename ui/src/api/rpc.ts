import { invoke } from '@tauri-apps/api/core';
import { listen, type UnlistenFn } from '@tauri-apps/api/event';
import type {
  AppState,
  ConnectParams,
  DriveFolderItem,
  FolderDropPayload,
  FoldersResult,
  GitAccountsResult,
  GitChangeItem,
  GitDraftItem,
  GitListResult,
  GitRemoteRepo,
  GitSyncMode,
  ListParams,
  ListResult,
  MapParams,
  PickedLocal,
  PreviewResult,
  SaveAccountParams,
  SortField,
  VersionItem
} from '../types';

let currentStoreId = '';

function callRpc<T>(method: string, params: Record<string, unknown> = {}): Promise<T> {
  const finalParams =
    currentStoreId && method !== 'git' && method !== 'connect' && method !== 'selectStore'
      ? { ...params, storeId: currentStoreId }
      : params;
  return invoke<T>('rpc', { method, params: finalParams });
}

export const rpc = {
  async state(): Promise<AppState> {
    const s = await callRpc<AppState>('state');
    if (!currentStoreId && s?.config?.bucket) {
      currentStoreId = s.config.bucket;
    }
    return s;
  },

  selectStore(bucket: string): Promise<boolean> {
    return callRpc<boolean>('selectStore', { bucket });
  },

  connect(params: ConnectParams): Promise<boolean> {
    return callRpc<boolean>('connect', {
      bucket: params.bucket,
      region: params.region,
      endpoint: params.endpoint,
      keyId: params.keyId,
      secret: params.secret
    });
  },

  list(params: ListParams): Promise<ListResult> {
    return callRpc<ListResult>('list', {
      path: params.path,
      scope: params.scope,
      query: params.query,
      tagId: params.tagId,
      sort: params.sort,
      desc: params.desc,
      offset: params.offset,
      limit: params.limit,
      ...(params.reveal ? { reveal: params.reveal } : {})
    });
  },

  mkdir(parent: string, name: string): Promise<boolean> {
    return callRpc<boolean>('mkdir', { parent, name });
  },

  upload(parent: string, dropId?: number): Promise<boolean> {
    return callRpc<boolean>('upload', dropId === undefined ? { parent } : { parent, dropId });
  },

  download(path: string): Promise<boolean> {
    return callRpc<boolean>('download', { path });
  },

  delete(path: string): Promise<boolean> {
    return callRpc<boolean>('delete', { path });
  },

  rename(path: string, name: string): Promise<boolean> {
    return callRpc<boolean>('rename', { path, name });
  },

  copy(path: string, parent: string): Promise<boolean> {
    return callRpc<boolean>('copy', { path, parent });
  },

  move(path: string, parent: string): Promise<boolean> {
    return callRpc<boolean>('move', { path, parent });
  },

  preview(path: string): Promise<PreviewResult> {
    return callRpc<PreviewResult>('preview', { path });
  },

  fileTypes(extensions: string[]): Promise<Record<string, { icon: string; name: string }>> {
    return callRpc<Record<string, { icon: string; name: string }>>('fileTypes', { extensions });
  },

  addTag(name: string, color: string): Promise<boolean> {
    return callRpc<boolean>('addTag', { name, color });
  },

  removeTag(id: string): Promise<boolean> {
    return callRpc<boolean>('removeTag', { id });
  },

  decorate(path: string, color: string, icon: string, tags: string[]): Promise<boolean> {
    return callRpc<boolean>('decorate', { path, color, icon, tags });
  },

  versions(path: string): Promise<VersionItem[]> {
    return callRpc<VersionItem[]>('versions', { path });
  },

  restore(path: string, id: string): Promise<boolean> {
    return callRpc<boolean>('restore', { path, id });
  },

  trash(offset: number, limit: number, sort?: SortField, desc?: boolean): Promise<ListResult> {
    return callRpc<ListResult>('trash', { offset, limit, sort, desc });
  },

  undelete(path: string): Promise<boolean> {
    return callRpc<boolean>('undelete', { path });
  },

  pickLocal(): Promise<PickedLocal | null> {
    return callRpc<PickedLocal | null>('pickLocal');
  },

  dropFolder(dropId: number, index: number): Promise<PickedLocal> {
    return callRpc<PickedLocal>('dropFolder', { dropId, index });
  },

  driveFolders(local: string): Promise<DriveFolderItem[]> {
    return callRpc<DriveFolderItem[]>('driveFolders', { local });
  },

  folders(path: string, offset: number): Promise<FoldersResult> {
    return callRpc<FoldersResult>('folders', { path, offset });
  },

  map(params: MapParams): Promise<boolean> {
    const payload: Record<string, unknown> = {
      local: params.local,
      path: params.path,
      mode: params.mode
    };
    if (params.folders !== undefined) {
      payload.folders = params.folders;
    }
    return callRpc<boolean>('map', payload);
  },

  unmap(path: string): Promise<boolean> {
    return callRpc<boolean>('unmap', { path });
  },

  openLocal(path: string): Promise<boolean> {
    return callRpc<boolean>('openLocal', { path });
  },

  sync(): Promise<boolean> {
    return callRpc<boolean>('sync');
  },

  rescan(): Promise<boolean> {
    return callRpc<boolean>('rescan');
  },

  git: {
    list(): Promise<GitListResult> {
      return callRpc<GitListResult>('git', { op: 'list' });
    },
    accounts(): Promise<GitAccountsResult> {
      return callRpc<GitAccountsResult>('git', { op: 'accounts' });
    },
    pickKey(): Promise<string> {
      return callRpc<string>('git', { op: 'pickKey' });
    },
    saveAccount(params: SaveAccountParams): Promise<string> {
      return callRpc<string>('git', { op: 'saveAccount', ...params });
    },
    removeAccount(accountId: string): Promise<string> {
      return callRpc<string>('git', { op: 'removeAccount', accountId });
    },
    restoreAccounts(): Promise<string> {
      return callRpc<string>('git', { op: 'restoreAccounts' });
    },
    add(): Promise<string> {
      return callRpc<string>('git', { op: 'add' });
    },
    remotes(accountId: string): Promise<GitRemoteRepo[]> {
      return callRpc<GitRemoteRepo[]>('git', { op: 'remotes', accountId });
    },
    clone(remote: string, accountId: string): Promise<string> {
      return callRpc<string>('git', { op: 'clone', remote, accountId });
    },
    trust(path: string): Promise<string> {
      return callRpc<string>('git', { op: 'trust', path });
    },
    isTrusted(path: string): Promise<boolean> {
      return callRpc<boolean>('git', { op: 'isTrusted', path });
    },
    projectList(
      path: string,
      relative: string,
      query: string,
      sort: SortField,
      desc: boolean,
      offset: number,
      limit: number,
      reveal?: string
    ): Promise<ListResult> {
      return callRpc<ListResult>('git', {
        op: 'projectList',
        path,
        relative,
        query,
        sort,
        desc,
        offset,
        limit,
        ...(reveal ? { reveal } : {})
      });
    },
    projectPreview(path: string, relative: string): Promise<PreviewResult> {
      return callRpc<PreviewResult>('git', { op: 'projectPreview', path, relative });
    },
    settings(
      path: string,
      mode: GitSyncMode,
      color: string,
      tags: string[],
      inherited: boolean
    ): Promise<string> {
      return callRpc<string>('git', { op: 'settings', path, mode, color, tags, inherited });
    },
    link(path: string, remote: string, accountId: string, remoteName = 'origin'): Promise<string> {
      return callRpc<string>('git', { op: 'link', path, remote, accountId, remoteName });
    },
    create(path: string, name: string, accountId: string): Promise<string> {
      return callRpc<string>('git', { op: 'create', path, name, accountId });
    },
    bind(path: string, remoteName: string, accountId: string): Promise<string> {
      return callRpc<string>('git', { op: 'bind', path, remoteName, accountId });
    },
    pushMany(path: string, remotes: string[]): Promise<string> {
      return callRpc<string>('git', { op: 'pushMany', path, remotes });
    },
    fetch(path: string): Promise<string> {
      return callRpc<string>('git', { op: 'fetch', path });
    },
    pull(path: string): Promise<string> {
      return callRpc<string>('git', { op: 'pull', path });
    },
    push(path: string): Promise<string> {
      return callRpc<string>('git', { op: 'push', path });
    },
    sync(path: string): Promise<string> {
      return callRpc<string>('git', { op: 'sync', path });
    },
    open(path: string): Promise<string> {
      return callRpc<string>('git', { op: 'open', path });
    },
    code(path: string): Promise<string> {
      return callRpc<string>('git', { op: 'code', path });
    },
    web(path: string): Promise<string> {
      return callRpc<string>('git', { op: 'web', path });
    },
    branches(path: string): Promise<string[]> {
      return callRpc<string[]>('git', { op: 'branches', path });
    },
    switch(path: string, branch: string, create: boolean): Promise<string> {
      return callRpc<string>('git', { op: 'switch', path, branch, create });
    },
    history(path: string): Promise<string[]> {
      return callRpc<string[]>('git', { op: 'history', path });
    },
    changes(path: string): Promise<GitChangeItem[]> {
      return callRpc<GitChangeItem[]>('git', { op: 'changes', path });
    },
    commit(path: string, files: string[], message: string): Promise<string> {
      return callRpc<string>('git', { op: 'commit', path, files, message });
    },
    save(path: string, files: string[]): Promise<string> {
      return callRpc<string>('git', { op: 'save', path, files });
    },
    drafts(path: string): Promise<GitDraftItem[]> {
      return callRpc<GitDraftItem[]>('git', { op: 'drafts', path });
    },
    otherDrafts(): Promise<string[]> {
      return callRpc<string[]>('git', { op: 'otherDrafts' });
    },
    diff(path: string, id: string): Promise<string> {
      return callRpc<string>('git', { op: 'diff', path, id });
    },
    restore(path: string, id: string): Promise<string> {
      return callRpc<string>('git', { op: 'restore', path, id });
    }
  }
};

export function onBackendChanged(handler: () => void): Promise<UnlistenFn> {
  return listen('changed', () => {
    handler();
  });
}

export function onGitChanged(handler: () => void): Promise<UnlistenFn> {
  return listen('git-changed', () => {
    handler();
  });
}

export function onBackendStatus(handler: (message: string) => void): Promise<UnlistenFn> {
  return listen<string>('status', (event) => {
    handler(typeof event.payload === 'string' ? event.payload : '');
  });
}

export function onFolderDrag(handler: (dragging: boolean) => void): Promise<UnlistenFn> {
  return listen<boolean>('folder-drag', (event) => {
    handler(Boolean(event.payload));
  });
}

export function onFolderDrop(handler: (payload: FolderDropPayload) => void): Promise<UnlistenFn> {
  return listen<FolderDropPayload>('folder-drop', (event) => {
    if (event.payload && typeof event.payload === 'object') {
      handler(event.payload);
    }
  });
}
