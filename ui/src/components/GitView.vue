<script setup lang="ts">
import { computed, onBeforeUnmount, onMounted, reactive, ref, watch } from 'vue';
import type { UnlistenFn } from '@tauri-apps/api/event';
import EntryIcon from './EntryIcon.vue';
import UiIcon from './UiIcon.vue';
import ContextMenu, { type ContextMenuItem } from './ContextMenu.vue';
import type { ConfirmState } from './Dialogs.vue';
import GitRemotesModal from './git/GitRemotesModal.vue';
import GitBranchModal from './git/GitBranchModal.vue';
import GitChangesModal from './git/GitChangesModal.vue';
import GitDraftsModal from './git/GitDraftsModal.vue';
import GitHistoryModal from './git/GitHistoryModal.vue';
import GitSettingsModal from './git/GitSettingsModal.vue';
import GitRemoteLinkModal from './git/GitRemoteLinkModal.vue';
import GitBindModal from './git/GitBindModal.vue';
import GitAccountsSection from './git/GitAccountsSection.vue';
import { onGitChanged, rpc } from '../api/rpc';
import {
  accountDisplayName,
  accountShortTag,
  gitModeLabel,
  providerLabel
} from '../utils/gitAccounts';
import {
  FOLDER_COLOR_PRESETS,
  type Account,
  type GitRepo,
  type GitSyncMode,
  type Tag
} from '../types';

type RepoStatusTone = 'danger' | 'warn' | 'info' | 'accent' | 'ok' | 'muted';

interface RepoStatusMeta {
  text: string;
  tone: RepoStatusTone;
  title: string;
  action?: 'trust' | 'viewChanges' | 'bind';
}

const props = defineProps<{
  tags: Tag[];
  tagsMap: Map<string, Tag>;
  searchQuery: string;
}>();

const emit = defineEmits<{
  notify: [text: string, kind?: 'info' | 'success' | 'error'];
  recordError: [actionLabel: string, err: unknown, retry?: () => Promise<void>];
  requestConfirm: [state: ConfirmState];
  openAddTag: [];
  openProject: [path: string];
  newNoteForProject: [repo: GitRepo];
  viewNotesForProject: [repo: GitRepo];
  updateMeta: [meta: { count: number; total: number; accountCount: number; loading: boolean }];
  modalOpenChange: [open: boolean];
}>();

const accounts = ref<Account[]>([]);
const stores = ref<string[]>([]);
const repos = ref<GitRepo[]>([]);
const otherDraftPaths = ref<Set<string>>(new Set());
const filterScope = ref<string>('all'); // 'all' | 'local' | account.id
const loading = ref(false);
const actionBusy = ref(false);
const busyPaths = ref<Set<string>>(new Set());
const selectedPath = ref('');
const addMenuOpen = ref(false);
const addMenuRef = ref<HTMLElement | null>(null);

// Modals state
const accountsModalOpen = ref(false);
const accountsSectionRef = ref<InstanceType<typeof GitAccountsSection> | null>(null);
const remotesModalOpen = ref(false);
const remotesInitialTab = ref<'remotes' | 'url'>('remotes');
const branchRepo = ref<GitRepo | null>(null);
const changesRepo = ref<GitRepo | null>(null);
const changesMode = ref<'view' | 'commit' | 'save'>('view');
const draftsRepo = ref<GitRepo | null>(null);
const historyRepo = ref<GitRepo | null>(null);
const settingsRepo = ref<GitRepo | null>(null);
const settingsSaving = ref(false);
const linkRepo = ref<GitRepo | null>(null);
const linkMode = ref<'link' | 'create'>('link');
const bindRepoPath = ref('');

// Context menu state
const ctxMenu = reactive<{
  visible: boolean;
  x: number;
  y: number;
  items: ContextMenuItem[];
  targetRepo: GitRepo | null;
}>({
  visible: false,
  x: 0,
  y: 0,
  items: [],
  targetRepo: null
});

const accountsMap = computed(() => {
  const m = new Map<string, Account>();
  for (const a of accounts.value) {
    m.set(a.id, a);
  }
  return m;
});

const bindRepo = computed<GitRepo | null>(() =>
  bindRepoPath.value ? repos.value.find((r) => r.path === bindRepoPath.value) || null : null
);

const settingsRepoAccount = computed<Account | null>(() =>
  settingsRepo.value?.accountId ? accountsMap.value.get(settingsRepo.value.accountId) || null : null
);

const activeFilterAccountId = computed(() =>
  filterScope.value !== 'all' && filterScope.value !== 'local' ? filterScope.value : ''
);

const localOnlyCount = computed(() => repos.value.filter((r) => !r.accountId).length);

const accountRepoCounts = computed(() => {
  const counts = new Map<string, number>();
  for (const r of repos.value) {
    if (r.accountId) {
      counts.set(r.accountId, (counts.get(r.accountId) || 0) + 1);
    }
  }
  return counts;
});

const localRemotes = computed(() => {
  const s = new Set<string>();
  for (const r of repos.value) {
    if (r.accountId && r.remote) {
      s.add(`${r.accountId}::${r.remote.trim().toLowerCase()}`);
    }
  }
  return s;
});

const filteredRepos = computed(() => {
  const q = props.searchQuery.trim().toLowerCase();
  return repos.value.filter((r) => {
    if (filterScope.value === 'local') {
      if (r.accountId) return false;
    } else if (filterScope.value !== 'all') {
      if (r.accountId !== filterScope.value) return false;
    }

    if (!q) return true;
    const acc = r.accountId ? accountsMap.value.get(r.accountId) : null;
    if (
      r.name.toLowerCase().includes(q) ||
      r.branch.toLowerCase().includes(q) ||
      r.remote.toLowerCase().includes(q) ||
      (r.remoteName || '').toLowerCase().includes(q) ||
      r.path.toLowerCase().includes(q) ||
      (acc &&
        (acc.label.toLowerCase().includes(q) ||
          acc.login.toLowerCase().includes(q) ||
          acc.provider.toLowerCase().includes(q)))
    ) {
      return true;
    }
    for (const tid of r.tags || []) {
      const t = props.tagsMap.get(tid);
      if (t && t.name.toLowerCase().includes(q)) return true;
    }
    return false;
  });
});

const anyModalOpen = computed(
  () =>
    accountsModalOpen.value ||
    remotesModalOpen.value ||
    !!branchRepo.value ||
    !!changesRepo.value ||
    !!draftsRepo.value ||
    !!historyRepo.value ||
    !!settingsRepo.value ||
    !!linkRepo.value ||
    !!bindRepo.value
);

watch(anyModalOpen, (open) => {
  emit('modalOpenChange', open);
});

watch(
  () => [filteredRepos.value.length, repos.value.length, accounts.value.length, loading.value] as const,
  ([count, total, accountCount, isLoading]) => {
    emit('updateMeta', { count, total, accountCount, loading: isLoading });
  },
  { immediate: true }
);

function setPathBusy(path: string, busy: boolean) {
  const next = new Set(busyPaths.value);
  if (busy) next.add(path);
  else next.delete(path);
  busyPaths.value = next;
}

function resolveTags(tagIds: string[]): Tag[] {
  if (!tagIds || tagIds.length === 0) return [];
  const res: Tag[] = [];
  for (const id of tagIds) {
    const t = props.tagsMap.get(id);
    if (t) res.push(t);
  }
  return res;
}

function repoAccount(repo: GitRepo): Account | null {
  return repo.accountId ? accountsMap.value.get(repo.accountId) || null : null;
}

function hasOtherDraft(repo: GitRepo): boolean {
  return repo.trusted && otherDraftPaths.value.has(repo.path);
}

function isPendingBind(repo: GitRepo): boolean {
  return !repo.accountId && Boolean(repo.remote);
}

function hasBoundRemote(repo: GitRepo): boolean {
  return Boolean(repo.remote && repo.remote !== '待绑定' && repo.accountId);
}

function canFastForwardUpdate(repo: GitRepo): boolean {
  return (
    repo.trusted &&
    !repo.error &&
    hasBoundRemote(repo) &&
    repo.changed === 0 &&
    repo.behind > 0 &&
    repo.ahead === 0
  );
}

function repoTooltip(repo: GitRepo): string {
  const lines = [repo.path];
  const acc = repoAccount(repo);
  if (acc) {
    lines.push(`账户：${accountDisplayName(acc)} (${providerLabel(acc.provider)})`);
  } else if (repo.remote) {
    lines.push('账户：待绑定');
  } else {
    lines.push('账户：仅本地');
  }
  if (repo.remote && repo.remote !== '待绑定') {
    const remoteLabel = repo.remoteName ? `${repo.remoteName} · ${repo.remote}` : repo.remote;
    const extra = repo.targets && repo.targets.length > 1 ? `（共 ${repo.targets.length} 个远程）` : '';
    lines.push(`远程：${remoteLabel}${extra}`);
  }
  const tagList = resolveTags(repo.tags);
  if (tagList.length > 0) {
    lines.push(`标签：${tagList.map((t) => t.name).join('、')}`);
  }
  if (repo.trusted) {
    const scopeText = repo.inherited && repo.accountId ? '跟随账户' : '独立';
    lines.push(`策略：${gitModeLabel(repo.mode)}（${scopeText}）`);
  }
  return lines.join('\n');
}

function getRepoStatus(repo: GitRepo): RepoStatusMeta {
  if (!repo.trusted) {
    return {
      text: '待信任',
      tone: 'warn',
      title: '信任前不执行 Git 命令，点击确认信任',
      action: 'trust'
    };
  }
  if (isPendingBind(repo)) {
    return {
      text: '待绑定',
      tone: 'warn',
      title: repo.error
        ? `${repo.error}（点击绑定代码账户）`
        : '已关联远程仓库，尚未绑定代码账户（点击配置）',
      action: 'bind'
    };
  }
  const boundRemote = hasBoundRemote(repo);
  if (boundRemote && repo.ahead > 0 && repo.behind > 0) {
    const changeNote = repo.changed > 0 ? `；另有 ${repo.changed} 个未提交修改` : '';
    const errNote = repo.error ? `\n${repo.error}` : '';
    return {
      text: '已分叉',
      tone: 'danger',
      title: `分支已分叉：本地领先 ${repo.ahead} 个提交，落后远程 ${repo.behind} 个提交${changeNote}${errNote}`
    };
  }
  const isDirtyBehindHint =
    boundRemote &&
    repo.changed > 0 &&
    repo.behind > 0 &&
    repo.error.trim() === '已获取更新，请先处理本机修改';
  if (repo.error && !isDirtyBehindHint) {
    return {
      text: '异常',
      tone: 'danger',
      title: repo.error
    };
  }
  if (repo.changed > 0) {
    const extras: string[] = [];
    if (boundRemote && repo.behind > 0) extras.push(`远程有 ${repo.behind} 个更新`);
    if (boundRemote && repo.ahead > 0) extras.push(`本地有 ${repo.ahead} 个提交未推送`);
    const extraText = extras.length > 0 ? `；${extras.join('，')}` : '';
    return {
      text: '本机有修改',
      tone: 'warn',
      title: `本机有 ${repo.changed} 个文件未提交${extraText}（点击查看修改）`,
      action: 'viewChanges'
    };
  }
  if (!repo.remote) {
    return {
      text: '本地',
      tone: 'muted',
      title: '仅本地项目，尚未关联远程仓库'
    };
  }
  if (repo.behind > 0) {
    return {
      text: `${repo.behind} 个更新`,
      tone: 'info',
      title: `远程有 ${repo.behind} 个新提交，工作区干净可快进拉取`
    };
  }
  if (repo.ahead > 0) {
    return {
      text: '未推送',
      tone: 'accent',
      title: `本地有 ${repo.ahead} 个提交尚未推送到远程`
    };
  }
  return {
    text: '已是最新',
    tone: 'ok',
    title: '与上次获取的远程分支一致'
  };
}

function handleStatusClick(repo: GitRepo, status: RepoStatusMeta) {
  if (status.action === 'trust') {
    requestTrustRepo(repo);
  } else if (status.action === 'viewChanges') {
    changesMode.value = 'view';
    changesRepo.value = repo;
  } else if (status.action === 'bind') {
    bindRepoPath.value = repo.path;
  }
}

let isUnmounted = false;
let unlistenGitChanged: UnlistenFn | null = null;
let gitChangedTimer: number | undefined;
let otherDraftsSeq = 0;

async function loadOtherDrafts(): Promise<void> {
  const seq = ++otherDraftsSeq;
  try {
    const paths = await rpc.git.otherDrafts();
    if (isUnmounted || seq !== otherDraftsSeq) return;
    otherDraftPaths.value = new Set(Array.isArray(paths) ? paths : []);
  } catch {
    // 草稿读取失败不阻断项目列表
    if (!isUnmounted && seq === otherDraftsSeq) {
      otherDraftPaths.value = new Set();
    }
  }
}

async function refresh(silent = false): Promise<void> {
  if (!silent) loading.value = true;
  try {
    const res = await rpc.git.list();
    if (isUnmounted) return;
    accounts.value = Array.isArray(res?.accounts) ? res.accounts : [];
    stores.value = Array.isArray(res?.stores) ? res.stores : [];
    repos.value = Array.isArray(res?.repos) ? res.repos : [];
    if (
      filterScope.value !== 'all' &&
      filterScope.value !== 'local' &&
      !accounts.value.some((a) => a.id === filterScope.value)
    ) {
      filterScope.value = 'all';
    }
    if (!silent) {
      void loadOtherDrafts();
    }
  } catch (err) {
    if (!silent && !isUnmounted) {
      emit('recordError', '获取项目列表', err, () => refresh(false));
    }
  } finally {
    if (!silent && !isUnmounted) loading.value = false;
  }
}

defineExpose({ refresh });

function onDocMouseDown(e: MouseEvent) {
  if (addMenuOpen.value && addMenuRef.value && !addMenuRef.value.contains(e.target as Node)) {
    addMenuOpen.value = false;
  }
}

function onDocKeyDown(e: KeyboardEvent) {
  if (addMenuOpen.value && e.key === 'Escape') {
    addMenuOpen.value = false;
  }
}

onMounted(async () => {
  isUnmounted = false;
  window.addEventListener('mousedown', onDocMouseDown, true);
  window.addEventListener('keydown', onDocKeyDown, true);
  refresh(false);
  try {
    const fn = await onGitChanged(() => {
      window.clearTimeout(gitChangedTimer);
      gitChangedTimer = window.setTimeout(() => {
        if (!isUnmounted) refresh(true);
      }, 150);
    });
    if (isUnmounted) {
      fn();
    } else {
      unlistenGitChanged = fn;
    }
  } catch {
    // Non-Tauri environment fallback guard
  }
});

onBeforeUnmount(() => {
  isUnmounted = true;
  window.removeEventListener('mousedown', onDocMouseDown, true);
  window.removeEventListener('keydown', onDocKeyDown, true);
  window.clearTimeout(gitChangedTimer);
  if (unlistenGitChanged) {
    unlistenGitChanged();
    unlistenGitChanged = null;
  }
  emit('modalOpenChange', false);
});

async function handleAddLocalRepo() {
  if (actionBusy.value) return;
  actionBusy.value = true;
  try {
    const msg = await rpc.git.add();
    if (msg) emit('notify', msg, 'info');
    await refresh(true);
  } catch (err) {
    emit('recordError', '添加本机项目', err, handleAddLocalRepo);
  } finally {
    actionBusy.value = false;
  }
}

function openRemotesModal(tab: 'remotes' | 'url') {
  remotesInitialTab.value = tab;
  remotesModalOpen.value = true;
}

function onAddMenuSelect(action: 'local' | 'remotes' | 'url') {
  addMenuOpen.value = false;
  if (action === 'local') {
    handleAddLocalRepo();
  } else {
    openRemotesModal(action);
  }
}

function requestTrustRepo(repo: GitRepo) {
  emit('requestConfirm', {
    title: '确认信任项目',
    message: `确认信任本机项目「${repo.name}」吗？`,
    detail: `目录路径：${repo.path}\n信任前云匣不会在此目录执行任何 Git 命令；信任后将允许查询状态、拉取更新、切换分支与草稿恢复。请确保该项目来源可信。`,
    confirmText: '确认信任',
    onConfirm: async () => {
      try {
        const msg = await rpc.git.trust(repo.path);
        emit('notify', msg || `已信任项目「${repo.name}」`, 'success');
        await refresh(true);
      } catch (err) {
        emit('recordError', `信任「${repo.name}」`, err);
      }
    }
  });
}

async function runRepoOp(
  repo: GitRepo,
  label: string,
  fn: (path: string) => Promise<string>,
  shouldRefresh = true
) {
  if (!repo.trusted) {
    requestTrustRepo(repo);
    return;
  }
  if (busyPaths.value.has(repo.path)) return;
  setPathBusy(repo.path, true);
  try {
    const msg = await fn(repo.path);
    if (msg) emit('notify', msg, 'success');
    if (shouldRefresh) await refresh(true);
  } catch (err) {
    emit('recordError', `${label}「${repo.name}」`, err);
  } finally {
    setPathBusy(repo.path, false);
  }
}

async function openInExplorer(repo: GitRepo) {
  try {
    const msg = await rpc.git.open(repo.path);
    if (msg) emit('notify', msg, 'info');
  } catch (err) {
    emit('recordError', '打开项目目录', err);
  }
}

async function handleSaveSettings(payload: {
  path: string;
  mode: GitSyncMode;
  color: string;
  tags: string[];
  inherited: boolean;
}) {
  if (settingsSaving.value) return;
  settingsSaving.value = true;
  try {
    const msg = await rpc.git.settings(
      payload.path,
      payload.mode,
      payload.color,
      payload.tags,
      payload.inherited
    );
    settingsRepo.value = null;
    emit('notify', msg || '项目设置已保存', 'success');
    await refresh(true);
  } catch (err) {
    emit('recordError', '保存项目设置', err);
  } finally {
    settingsSaving.value = false;
  }
}

async function handleQuickColor(color: string) {
  const repo = ctxMenu.targetRepo;
  if (!repo || !repo.trusted || settingsSaving.value) return;
  const cur = (repo.color || '').toLowerCase();
  const same =
    color === '' ? cur === '' || cur === '#4da3ff' : cur === color.toLowerCase();
  if (same) return;
  await handleSaveSettings({
    path: repo.path,
    mode: repo.mode,
    color,
    tags: [...(repo.tags || [])],
    inherited: Boolean(repo.inherited)
  });
}

async function handleQuickToggleTag(tagId: string) {
  const repo = ctxMenu.targetRepo;
  if (!repo || !repo.trusted || settingsSaving.value) return;
  const cur = repo.tags || [];
  const next = cur.includes(tagId) ? cur.filter((id) => id !== tagId) : [...cur, tagId];
  await handleSaveSettings({
    path: repo.path,
    mode: repo.mode,
    color: repo.color || '',
    tags: next,
    inherited: Boolean(repo.inherited)
  });
}

function buildRepoMenu(repo: GitRepo): ContextMenuItem[] {
  if (!repo.trusted) {
    return [
      { id: 'trust', label: '确认信任此项目...', icon: 'shield' },
      { id: 'div-ut', divider: true },
      { id: 'open', label: '打开项目目录', icon: 'folderOpen' }
    ];
  }

  const curColor = (repo.color || '').toLowerCase();
  const canRemoteOp = hasBoundRemote(repo);
  const noRemoteReason = !repo.remote ? '尚未关联远程仓库' : '尚未绑定代码账户';

  const menu: ContextMenuItem[] = [
    { id: 'open', label: '打开', title: '在云匣中浏览项目文件', icon: 'folderOpen' },
    { id: 'openExplorer', label: '在资源管理器中打开', icon: 'folderOpen' },
    { id: 'code', label: '用 VS Code 打开', icon: 'code' },
    { id: 'div-1', divider: true },
    {
      id: 'pull',
      label: '拉取最新代码',
      title: canRemoteOp ? '仅拉取远程最新代码 (Pull)，不会推送' : noRemoteReason,
      icon: 'download',
      disabled: !canRemoteOp
    },
    { id: 'branches', label: '切换分支...', icon: 'gitBranch' },
    { id: 'viewChanges', label: '查看修改...', title: '只读查看当前工作区修改文件', icon: 'eye' },
    { id: 'div-2', divider: true },
    {
      id: 'quick-colors',
      kind: 'colors',
      label: '颜色',
      colors: FOLDER_COLOR_PRESETS.filter((p) => p.value.toLowerCase() !== '#4da3ff').map((p) => ({
        value: p.value,
        label: p.label,
        active:
          p.value === ''
            ? curColor === '' || curColor === '#4da3ff'
            : curColor === p.value.toLowerCase()
      })),
      disabled: settingsSaving.value
    }
  ];

  if (props.tags.length > 0) {
    const selected = new Set(repo.tags || []);
    menu.push({
      id: 'submenu-tags',
      label: '标签',
      icon: 'tag',
      children: [
        {
          id: 'quick-tags',
          kind: 'tags',
          tags: props.tags.map((t) => ({
            id: t.id,
            name: t.name,
            color: t.color,
            selected: selected.has(t.id)
          })),
          disabled: settingsSaving.value
        }
      ]
    });
  }

  const moreGitItems: ContextMenuItem[] = [
    {
      id: 'sync',
      label: '同步（拉取并推送）',
      title: canRemoteOp
        ? '对同名已有分支按需拉取并推送，不会自动提交；新分支首次发布请用「推送到远程」'
        : noRemoteReason,
      icon: 'sync',
      disabled: !canRemoteOp
    },
    {
      id: 'fetch',
      label: '获取远程状态 (Fetch)',
      title: canRemoteOp ? '仅获取远程更新信息，不修改工作区' : noRemoteReason,
      icon: 'refresh',
      disabled: !canRemoteOp
    },
    { id: 'commit', label: '提交修改...', icon: 'gitCommit' },
    {
      id: 'push',
      label: '推送到远程 (Push)',
      title: canRemoteOp ? '将本地已提交内容推送到远程仓库' : noRemoteReason,
      icon: 'upload',
      disabled: !canRemoteOp
    },
    { id: 'history', label: '提交历史...', icon: 'history' },
    { id: 'div-more-1', divider: true },
    {
      id: 'saveDraft',
      label: repo.draftBucket ? `保存 OSS 草稿 (${repo.draftBucket})...` : '保存 OSS 草稿 (未授权)...',
      icon: 'cloud'
    },
    { id: 'drafts', label: '草稿与差异恢复...', icon: 'archive' },
    { id: 'div-more-2', divider: true },
    { id: 'bind', label: '远程与账户 / 多远程推送...', icon: 'globe' },
    {
      id: 'link',
      label: repo.remote ? '添加远程地址...' : '关联现有远程仓库...',
      icon: 'link'
    }
  ];

  if (!repo.remote) {
    moreGitItems.push({ id: 'create', label: '创建私有仓库并关联...', icon: 'plus' });
  }

  menu.push(
    { id: 'div-3', divider: true },
    {
      id: 'web',
      label: '打开远程仓库',
      title: canRemoteOp ? '在浏览器中打开远程仓库' : noRemoteReason,
      icon: 'globe',
      disabled: !canRemoteOp
    },
    {
      id: 'submenu-notes',
      label: '关联笔记',
      icon: 'note',
      children: [
        { id: 'note-new', label: '新建关联笔记', icon: 'plus' },
        { id: 'note-view', label: '查看关联笔记', icon: 'search' }
      ]
    },
    { id: 'settings', label: '项目设置...', icon: 'settings' },
    {
      id: 'submenu-git',
      label: '更多 Git 操作',
      icon: 'more',
      children: moreGitItems
    }
  );

  return menu;
}

function openRepoContextMenu(e: MouseEvent, repo: GitRepo) {
  e.preventDefault();
  e.stopPropagation();
  addMenuOpen.value = false;
  selectedPath.value = repo.path;
  ctxMenu.targetRepo = repo;
  ctxMenu.x = e.clientX;
  ctxMenu.y = e.clientY;
  ctxMenu.items = buildRepoMenu(repo);
  ctxMenu.visible = true;
}

function openRepoMoreMenu(e: MouseEvent, repo: GitRepo) {
  e.stopPropagation();
  addMenuOpen.value = false;
  selectedPath.value = repo.path;
  const btn = e.currentTarget as HTMLElement | null;
  const rect = btn?.getBoundingClientRect();
  ctxMenu.targetRepo = repo;
  ctxMenu.x = rect ? rect.left : e.clientX;
  ctxMenu.y = rect ? rect.bottom + 4 : e.clientY;
  ctxMenu.items = buildRepoMenu(repo);
  ctxMenu.visible = true;
}

function handleContextSelect(id: string) {
  const repo = ctxMenu.targetRepo;
  if (!repo) return;
  switch (id) {
    case 'trust':
      requestTrustRepo(repo);
      break;
    case 'sync':
      runRepoOp(repo, '同步', rpc.git.sync);
      break;
    case 'fetch':
      runRepoOp(repo, '获取', rpc.git.fetch);
      break;
    case 'pull':
      runRepoOp(repo, '拉取最新代码', rpc.git.pull);
      break;
    case 'push':
      runRepoOp(repo, '推送', rpc.git.push);
      break;
    case 'branches':
      branchRepo.value = repo;
      break;
    case 'viewChanges':
      changesMode.value = 'view';
      changesRepo.value = repo;
      break;
    case 'commit':
      changesMode.value = 'commit';
      changesRepo.value = repo;
      break;
    case 'saveDraft':
      changesMode.value = 'save';
      changesRepo.value = repo;
      break;
    case 'drafts':
      draftsRepo.value = repo;
      break;
    case 'history':
      historyRepo.value = repo;
      break;
    case 'settings':
      settingsRepo.value = repo;
      break;
    case 'bind':
      bindRepoPath.value = repo.path;
      break;
    case 'link':
      linkMode.value = 'link';
      linkRepo.value = repo;
      break;
    case 'create':
      linkMode.value = 'create';
      linkRepo.value = repo;
      break;
    case 'open':
      if (repo.trusted) {
        emit('openProject', repo.path);
      } else {
        openInExplorer(repo);
      }
      break;
    case 'openExplorer':
      openInExplorer(repo);
      break;
    case 'code':
      runRepoOp(repo, '用 VS Code 打开', rpc.git.code, false);
      break;
    case 'web':
      runRepoOp(repo, '打开远程仓库', rpc.git.web, false);
      break;
    case 'note-new':
      emit('newNoteForProject', repo);
      break;
    case 'note-view':
      emit('viewNotesForProject', repo);
      break;
  }
}

function onRowDblClick(e: MouseEvent, repo: GitRepo) {
  if ((e.target as HTMLElement | null)?.closest('button')) return;
  emit('openProject', repo.path);
}

async function handleModalDone(message: string) {
  remotesModalOpen.value = false;
  branchRepo.value = null;
  changesRepo.value = null;
  draftsRepo.value = null;
  linkRepo.value = null;
  bindRepoPath.value = '';
  emit('notify', message, 'success');
  await refresh(true);
}

async function handleBindUpdated(message: string) {
  emit('notify', message, 'success');
  await refresh(true);
}

function openAddRemoteFromBind(repo: GitRepo) {
  bindRepoPath.value = '';
  linkMode.value = 'link';
  linkRepo.value = repo;
}
</script>

<template>
  <section class="git-page">
    <!-- Single-row Compact Top Bar -->
    <div class="git-topbar">
      <div class="filter-strip" role="tablist" aria-label="项目筛选">
        <button
          type="button"
          class="filter-chip"
          :class="{ active: filterScope === 'all' }"
          @click="filterScope = 'all'"
        >
          <span>全部</span>
          <span class="chip-cnt">{{ repos.length }}</span>
        </button>

        <button
          v-for="acc in accounts"
          :key="acc.id"
          type="button"
          class="filter-chip"
          :class="{ active: filterScope === acc.id }"
          :title="`${accountDisplayName(acc)} · ${providerLabel(acc.provider)}`"
          @click="filterScope = acc.id"
        >
          <span class="chip-label">{{ accountShortTag(acc) }}</span>
          <span class="chip-cnt">{{ accountRepoCounts.get(acc.id) || 0 }}</span>
        </button>

        <button
          type="button"
          class="filter-chip"
          :class="{ active: filterScope === 'local' }"
          @click="filterScope = 'local'"
        >
          <span>本地</span>
          <span class="chip-cnt">{{ localOnlyCount }}</span>
        </button>
      </div>

      <div class="topbar-actions">
        <button
          type="button"
          class="icon-btn acc-icon-btn"
          :class="{ empty: accounts.length === 0 }"
          :title="accounts.length > 0 ? `代码账户管理（已配置 ${accounts.length} 个）` : '配置代码账户'"
          aria-label="代码账户管理"
          @click="accountsModalOpen = true"
        >
          <UiIcon name="globe" :size="15" />
        </button>

        <div ref="addMenuRef" class="add-dropdown">
          <button
            type="button"
            class="btn btn-primary btn-sm add-project-btn"
            :disabled="actionBusy"
            :aria-expanded="addMenuOpen"
            aria-haspopup="menu"
            @click.stop="addMenuOpen = !addMenuOpen"
          >
            <UiIcon name="plus" :size="14" />
            <span>添加项目</span>
            <UiIcon name="chevronDown" :size="12" class="add-caret" />
          </button>

          <div v-if="addMenuOpen" class="add-menu" role="menu">
            <button type="button" class="add-menu-item" role="menuitem" @click="onAddMenuSelect('local')">
              <UiIcon name="folderOpen" :size="14" />
              <span>添加本机</span>
            </button>
            <button type="button" class="add-menu-item" role="menuitem" @click="onAddMenuSelect('remotes')">
              <UiIcon name="download" :size="14" />
              <span>从远程克隆</span>
            </button>
            <button type="button" class="add-menu-item" role="menuitem" @click="onAddMenuSelect('url')">
              <UiIcon name="link" :size="14" />
              <span>输入地址克隆</span>
            </button>
          </div>
        </div>
      </div>
    </div>

    <!-- Main Scrollable Table Area -->
    <div class="git-scroll" @click="selectedPath = ''">
      <div v-if="loading && repos.length === 0" class="center-state">
        <span class="spinner" />
        <span>正在加载项目...</span>
      </div>

      <div v-else-if="repos.length === 0" class="empty-state">
        <UiIcon name="gitBranch" :size="24" class="empty-ico" />
        <div class="empty-title">暂无项目</div>
        <div class="empty-actions">
          <button type="button" class="btn btn-primary btn-sm" :disabled="actionBusy" @click="handleAddLocalRepo">
            <UiIcon name="plus" :size="14" />
            <span>添加本机</span>
          </button>
          <button
            v-if="accounts.length === 0"
            type="button"
            class="btn btn-secondary btn-sm"
            @click="accountsModalOpen = true"
          >
            <UiIcon name="globe" :size="14" />
            <span>配置代码账户</span>
          </button>
          <button
            v-else
            type="button"
            class="btn btn-secondary btn-sm"
            @click="openRemotesModal('remotes')"
          >
            <UiIcon name="download" :size="14" />
            <span>从远程克隆</span>
          </button>
        </div>
      </div>

      <div v-else-if="filteredRepos.length === 0" class="center-state">
        <span>
          {{ searchQuery ? `未找到与「${searchQuery}」匹配的项目` : '当前筛选条件下暂无项目' }}
        </span>
      </div>

      <div v-else class="repo-table-wrap">
        <div class="repo-header">
          <div class="col-repo">名称</div>
          <div class="col-branch">分支</div>
          <div class="col-status">状态</div>
          <div class="col-actions">操作</div>
        </div>

        <div class="repo-body">
          <div
            v-for="repo in filteredRepos"
            :key="repo.path"
            class="repo-row"
            :class="{
              selected: selectedPath === repo.path,
              untrusted: !repo.trusted
            }"
            @click.stop="selectedPath = repo.path"
            @dblclick.stop="onRowDblClick($event, repo)"
            @contextmenu="openRepoContextMenu($event, repo)"
          >
            <!-- Column 1: Name, Colored Folder, Concise Owner, Tags -->
            <div class="cell-repo" :title="repoTooltip(repo)">
              <EntryIcon
                :name="repo.name"
                :folder="true"
                :color="repo.color"
                icon="code"
                :size="20"
              />
              <span class="repo-name">{{ repo.name }}</span>
              <span v-if="repoAccount(repo)" class="repo-owner">
                {{ accountShortTag(repoAccount(repo)!) }}
              </span>
              <span
                v-for="tag in resolveTags(repo.tags).slice(0, 2)"
                :key="tag.id"
                class="repo-tag-chip"
                :title="tag.name"
              >
                <span class="tag-dot" :style="{ backgroundColor: tag.color }" />
                <span class="repo-tag-name">{{ tag.name }}</span>
              </span>
              <span
                v-if="resolveTags(repo.tags).length > 2"
                class="repo-tag-more"
                :title="resolveTags(repo.tags).map((t) => t.name).join('、')"
              >
                +{{ resolveTags(repo.tags).length - 2 }}
              </span>
            </div>

            <!-- Column 2: Current Branch -->
            <div class="cell-branch">
              <span v-if="!repo.trusted" class="muted-text">未读取</span>
              <button
                v-else
                type="button"
                class="branch-pill-btn"
                :title="`当前分支：${repo.branch || 'HEAD'}（点击切换分支）`"
                @click.stop="branchRepo = repo"
                @dblclick.stop
              >
                <UiIcon name="gitBranch" :size="12" />
                <span class="branch-text">{{ repo.branch || 'HEAD' }}</span>
              </button>
            </div>

            <!-- Column 3: Single Primary Status + Lightweight Other-Device Draft Link -->
            <div class="cell-status">
              <button
                v-if="getRepoStatus(repo).action"
                type="button"
                class="status-text clickable"
                :class="`tone-${getRepoStatus(repo).tone}`"
                :title="getRepoStatus(repo).title"
                @click.stop="handleStatusClick(repo, getRepoStatus(repo))"
                @dblclick.stop
              >
                <span class="status-dot" />
                <span class="status-label">{{ getRepoStatus(repo).text }}</span>
              </button>
              <span
                v-else
                class="status-text"
                :class="`tone-${getRepoStatus(repo).tone}`"
                :title="getRepoStatus(repo).title"
              >
                <span class="status-dot" />
                <span class="status-label">{{ getRepoStatus(repo).text }}</span>
              </span>

              <button
                v-if="hasOtherDraft(repo)"
                type="button"
                class="draft-link-btn"
                title="其他设备有草稿，点击查看差异"
                @click.stop="draftsRepo = repo"
                @dblclick.stop
              >
                查看草稿
              </button>
            </div>

            <!-- Column 4: Primary Action + More Menu -->
            <div class="cell-actions" @dblclick.stop>
              <button
                v-if="!repo.trusted"
                type="button"
                class="row-action-btn trust-btn"
                title="确认信任后可执行 Git 操作"
                @click.stop="requestTrustRepo(repo)"
              >
                <UiIcon name="shield" :size="13" />
                <span>信任</span>
              </button>
              <button
                v-else-if="canFastForwardUpdate(repo)"
                type="button"
                class="row-action-btn update-btn"
                :disabled="busyPaths.has(repo.path)"
                :title="`远程有 ${repo.behind} 个更新，点击仅拉取最新代码 (Pull)`"
                @click.stop="runRepoOp(repo, '拉取最新代码', rpc.git.pull)"
              >
                <span v-if="busyPaths.has(repo.path)" class="mini-spinner" />
                <UiIcon v-else name="download" :size="13" />
                <span>更新</span>
              </button>
              <button
                v-else
                type="button"
                class="row-action-btn"
                title="在云匣中浏览项目文件"
                @click.stop="emit('openProject', repo.path)"
              >
                <UiIcon name="folderOpen" :size="13" />
                <span>打开</span>
              </button>

              <button
                type="button"
                class="icon-btn more-btn"
                title="更多操作"
                @click.stop="openRepoMoreMenu($event, repo)"
              >
                <UiIcon name="more" :size="15" />
              </button>
            </div>
          </div>
        </div>
      </div>
    </div>

    <!-- Context Menu -->
    <ContextMenu
      :visible="ctxMenu.visible"
      :x="ctxMenu.x"
      :y="ctxMenu.y"
      :items="ctxMenu.items"
      @select="handleContextSelect"
      @select-color="handleQuickColor"
      @toggle-tag="handleQuickToggleTag"
      @close="ctxMenu.visible = false"
    />

    <!-- Feature Modals -->
    <GitRemotesModal
      :visible="remotesModalOpen"
      :initial-tab="remotesInitialTab"
      :accounts="accounts"
      :initial-account-id="activeFilterAccountId"
      :local-remotes="localRemotes"
      @close="remotesModalOpen = false"
      @cloned="handleModalDone"
      @manage-accounts="accountsModalOpen = true"
    />

    <GitBranchModal
      :repo="branchRepo"
      @close="branchRepo = null"
      @switched="handleModalDone"
    />

    <GitChangesModal
      :repo="changesRepo"
      :mode="changesMode"
      @close="changesRepo = null"
      @done="handleModalDone"
      @open-accounts="accountsModalOpen = true"
    />

    <GitDraftsModal
      :repo="draftsRepo"
      @close="draftsRepo = null"
      @restored="handleModalDone"
    />

    <GitHistoryModal
      :repo="historyRepo"
      @close="historyRepo = null"
    />

    <GitSettingsModal
      :repo="settingsRepo"
      :account="settingsRepoAccount"
      :tags="tags"
      :submitting="settingsSaving"
      @close="settingsRepo = null"
      @save="handleSaveSettings"
      @open-add-tag="emit('openAddTag')"
    />

    <GitRemoteLinkModal
      :repo="linkRepo"
      :mode="linkMode"
      :accounts="accounts"
      @close="linkRepo = null"
      @done="handleModalDone"
      @manage-accounts="accountsModalOpen = true"
    />

    <GitBindModal
      :repo="bindRepo"
      :accounts="accounts"
      @close="bindRepoPath = ''"
      @bound="handleBindUpdated"
      @pushed="handleModalDone"
      @add-remote="openAddRemoteFromBind"
      @manage-accounts="accountsModalOpen = true"
    />

    <!-- Code Accounts Manager Modal -->
    <Teleport to="body">
      <div
        v-if="accountsModalOpen"
        class="modal-backdrop"
        @mousedown.self="accountsModalOpen = false"
      >
        <div class="modal-card accounts-modal-card" role="dialog" aria-modal="true">
          <div class="modal-header">
            <h3 class="modal-title">代码账户管理</h3>
            <div class="acc-modal-head-actions">
              <button
                type="button"
                class="btn btn-primary btn-sm"
                @click="accountsSectionRef?.openCreate()"
              >
                <UiIcon name="plus" :size="13" />
                <span>添加账户</span>
              </button>
              <button type="button" class="icon-btn" @click="accountsModalOpen = false">
                <UiIcon name="close" :size="15" />
              </button>
            </div>
          </div>

          <div class="modal-body">
            <GitAccountsSection
              ref="accountsSectionRef"
              :accounts="accounts"
              :stores="stores"
              :loading="loading"
              @changed="refresh(true)"
              @notify="(t, k) => emit('notify', t, k)"
              @record-error="(l, e, r) => emit('recordError', l, e, r)"
              @request-confirm="(s) => emit('requestConfirm', s)"
            />
          </div>

          <div class="modal-footer">
            <button type="button" class="btn btn-secondary" @click="accountsModalOpen = false">
              关闭
            </button>
          </div>
        </div>
      </div>
    </Teleport>
  </section>
</template>

<style scoped>
.git-page {
  flex: 1;
  min-height: 0;
  display: flex;
  flex-direction: column;
  background: var(--bg-app);
  overflow: hidden;
}

/* Single-row Compact Top Bar */
.git-topbar {
  display: flex;
  align-items: center;
  justify-content: space-between;
  gap: 8px;
  height: 42px;
  padding: 0 12px;
  background: var(--bg-app);
  border-bottom: 1px solid var(--border);
  flex-shrink: 0;
}

.filter-strip {
  display: flex;
  align-items: center;
  gap: 5px;
  min-width: 0;
  flex: 1;
  overflow-x: auto;
  scrollbar-width: none;
}

.filter-strip::-webkit-scrollbar {
  display: none;
}

.filter-chip {
  display: inline-flex;
  align-items: center;
  gap: 4px;
  height: 26px;
  padding: 0 9px;
  border-radius: var(--radius-md);
  border: 1px solid transparent;
  background: transparent;
  font-size: 12.5px;
  color: var(--text-secondary);
  white-space: nowrap;
  flex-shrink: 0;
  transition: background-color 0.1s ease, color 0.1s ease, border-color 0.1s ease;
}

.filter-chip:hover {
  background: var(--bg-hover);
  color: var(--text-primary);
}

.filter-chip.active {
  background: var(--bg-selected);
  border-color: var(--border-selected);
  color: var(--accent);
  font-weight: 500;
}

.chip-label {
  max-width: 112px;
  overflow: hidden;
  text-overflow: ellipsis;
}

.chip-cnt {
  font-size: 11px;
  opacity: 0.72;
}

.topbar-actions {
  display: flex;
  align-items: center;
  gap: 6px;
  flex-shrink: 0;
}

.acc-icon-btn {
  width: 28px;
  height: 28px;
  color: var(--text-secondary);
}

.acc-icon-btn:hover {
  color: var(--text-primary);
}

.acc-icon-btn.empty {
  color: var(--accent);
}

.add-dropdown {
  position: relative;
}

.add-project-btn {
  height: 28px;
  padding: 0 9px 0 10px;
  gap: 5px;
  font-size: 12.5px;
}

.add-caret {
  opacity: 0.85;
}

.add-menu {
  position: absolute;
  top: calc(100% + 4px);
  right: 0;
  min-width: 152px;
  padding: 4px;
  background: var(--bg-elevated);
  border: 1px solid var(--border);
  border-radius: var(--radius-lg);
  box-shadow: var(--shadow-popover);
  z-index: 220;
}

.add-menu-item {
  width: 100%;
  display: flex;
  align-items: center;
  gap: 8px;
  height: 31px;
  padding: 0 10px;
  border-radius: var(--radius-sm);
  font-size: 12.5px;
  color: var(--text-primary);
  text-align: left;
  transition: background-color 0.08s ease;
}

.add-menu-item:hover {
  background: var(--bg-hover);
}

/* Main Scrollable Area */
.git-scroll {
  flex: 1;
  min-height: 0;
  overflow: auto;
  background: var(--bg-app);
}

.center-state {
  min-height: 220px;
  height: 100%;
  display: flex;
  align-items: center;
  justify-content: center;
  gap: 8px;
  color: var(--text-secondary);
  font-size: 13px;
  padding: 24px;
}

.empty-state {
  min-height: 220px;
  height: 100%;
  display: flex;
  flex-direction: column;
  align-items: center;
  justify-content: center;
  gap: 10px;
  padding: 24px;
  text-align: center;
}

.empty-ico {
  color: var(--text-tertiary);
}

.empty-title {
  font-size: 13.5px;
  font-weight: 500;
  color: var(--text-secondary);
}

.empty-actions {
  display: flex;
  align-items: center;
  justify-content: center;
  flex-wrap: wrap;
  gap: 8px;
  margin-top: 2px;
}

/* Compact 4-Column Single-Line Windows Table */
.repo-table-wrap {
  min-width: 520px;
  padding: 2px 12px 14px;
}

.repo-header {
  position: sticky;
  top: 0;
  z-index: 10;
  display: grid;
  grid-template-columns: minmax(180px, 1.8fr) minmax(92px, 0.7fr) minmax(128px, 1fr) 98px;
  align-items: center;
  gap: 8px;
  height: 30px;
  padding: 0 10px;
  background: var(--bg-app);
  border-bottom: 1px solid var(--border);
  font-size: 12px;
  color: var(--text-secondary);
}

.col-actions {
  text-align: right;
}

.repo-body {
  display: flex;
  flex-direction: column;
  gap: 1px;
  padding-top: 3px;
}

.repo-row {
  display: grid;
  grid-template-columns: minmax(180px, 1.8fr) minmax(92px, 0.7fr) minmax(128px, 1fr) 98px;
  align-items: center;
  gap: 8px;
  height: 38px;
  padding: 0 10px;
  border-radius: var(--radius-md);
  border: 1px solid transparent;
  transition: background-color 0.08s ease;
}

.repo-row:hover {
  background: var(--bg-subtle);
}

.repo-row.selected {
  background: var(--bg-selected);
  border-color: var(--border-selected);
}

.repo-row.selected:hover {
  background: var(--bg-selected-hover);
}

.repo-row.untrusted {
  background: var(--warning-bg);
}

.repo-row.untrusted.selected {
  background: var(--bg-selected);
}

.cell-repo {
  display: flex;
  align-items: center;
  gap: 7px;
  min-width: 0;
  overflow: hidden;
}

.repo-name {
  font-size: 13px;
  font-weight: 500;
  color: var(--text-primary);
  overflow: hidden;
  text-overflow: ellipsis;
  white-space: nowrap;
  flex: 0 1 auto;
  min-width: 72px;
}

.repo-owner {
  font-size: 11.5px;
  color: var(--text-tertiary);
  overflow: hidden;
  text-overflow: ellipsis;
  white-space: nowrap;
  max-width: 84px;
  flex-shrink: 2;
  min-width: 0;
}

.repo-tag-chip {
  display: inline-flex;
  align-items: center;
  gap: 4px;
  padding: 0 5px;
  height: 17px;
  border-radius: 999px;
  background: var(--bg-subtle);
  border: 1px solid var(--border);
  font-size: 11px;
  color: var(--text-secondary);
  flex-shrink: 1;
  min-width: 22px;
  max-width: 72px;
  overflow: hidden;
}

.repo-tag-name {
  overflow: hidden;
  text-overflow: ellipsis;
  white-space: nowrap;
  min-width: 0;
}

.repo-tag-more {
  font-size: 11px;
  color: var(--text-tertiary);
  flex-shrink: 0;
}

@media (max-width: 1120px) {
  .repo-owner {
    display: none;
  }

  .repo-tag-chip {
    padding: 0;
    width: 14px;
    min-width: 14px;
    height: 14px;
    justify-content: center;
    background: transparent;
    border-color: transparent;
  }

  .repo-tag-name {
    display: none;
  }
}

.cell-branch {
  min-width: 0;
}

.muted-text {
  font-size: 12px;
  color: var(--text-tertiary);
}

.branch-pill-btn {
  display: inline-flex;
  align-items: center;
  gap: 4px;
  max-width: 100%;
  height: 23px;
  padding: 0 7px;
  border-radius: var(--radius-sm);
  color: var(--text-secondary);
  font-family: var(--font-mono);
  font-size: 12px;
  transition: background-color 0.1s ease, color 0.1s ease;
}

.branch-pill-btn:hover {
  background: var(--bg-hover);
  color: var(--accent);
}

.branch-text {
  overflow: hidden;
  text-overflow: ellipsis;
  white-space: nowrap;
}

.cell-status {
  display: flex;
  align-items: center;
  gap: 8px;
  min-width: 0;
  overflow: hidden;
}

.status-text {
  display: inline-flex;
  align-items: center;
  gap: 5px;
  min-width: 0;
  font-size: 12px;
  white-space: nowrap;
}

.status-text.clickable {
  padding: 2px 5px;
  margin-left: -5px;
  border-radius: var(--radius-sm);
}

.status-text.clickable:hover {
  background: var(--bg-hover);
}

.status-dot {
  width: 6px;
  height: 6px;
  border-radius: 50%;
  background: currentColor;
  flex-shrink: 0;
}

.status-label {
  overflow: hidden;
  text-overflow: ellipsis;
  white-space: nowrap;
}

.tone-danger {
  color: var(--danger);
}

.tone-warn {
  color: var(--warning);
}

.tone-info {
  color: var(--info);
}

.tone-accent {
  color: var(--accent);
}

.tone-ok {
  color: var(--success);
}

.tone-muted {
  color: var(--text-secondary);
}

.draft-link-btn {
  font-size: 11.5px;
  color: var(--accent);
  white-space: nowrap;
  flex-shrink: 0;
  padding: 1px 4px;
  border-radius: var(--radius-sm);
}

.draft-link-btn:hover {
  background: var(--accent-soft);
  text-decoration: underline;
}

.cell-actions {
  display: flex;
  align-items: center;
  justify-content: flex-end;
  gap: 4px;
}

.row-action-btn {
  display: inline-flex;
  align-items: center;
  gap: 4px;
  height: 25px;
  padding: 0 8px;
  border-radius: var(--radius-sm);
  border: 1px solid var(--border-strong);
  background: var(--bg-surface);
  font-size: 12px;
  color: var(--text-primary);
  white-space: nowrap;
}

.row-action-btn:hover:not(:disabled) {
  background: var(--bg-subtle);
  border-color: var(--accent);
  color: var(--accent);
}

.update-btn {
  border-color: var(--border-selected);
  background: var(--accent-soft);
  color: var(--accent);
  font-weight: 500;
}

.update-btn:hover:not(:disabled) {
  background: var(--bg-selected-hover);
  border-color: var(--accent);
  color: var(--accent-hover);
}

.trust-btn {
  border-color: var(--warning-border);
  background: var(--warning-bg);
  color: var(--warning);
  font-weight: 500;
}

.trust-btn:hover:not(:disabled) {
  background: var(--warning-bg);
  border-color: var(--warning);
  color: var(--warning);
}

.more-btn {
  width: 25px;
  height: 25px;
}

.mini-spinner {
  width: 11px;
  height: 11px;
  border: 1.5px solid rgba(0, 103, 192, 0.25);
  border-top-color: var(--accent);
  border-radius: 50%;
  animation: spin 0.7s linear infinite;
}

.accounts-modal-card {
  max-width: 640px;
}

.acc-modal-head-actions {
  display: flex;
  align-items: center;
  gap: 6px;
}
</style>
