export interface OssConfig {
  bucket: string;
  region: string;
  endpoint: string;
  keyId: string;
}

export interface Tag {
  id: string;
  name: string;
  color: string;
}

export type SyncMode = 'both' | 'upload' | 'download';

export interface Mapping {
  path: string;
  local: string;
  mode: SyncMode;
  git?: boolean;
  gitRoot?: string;
}

export interface PickedLocal {
  local: string;
  name: string;
}

export type FolderDropPayload =
  | { dropId: number; files: number; folders: number }
  | { error: string };

export interface DriveFolderItem {
  name: string;
  reason: string;
}

export interface MapParams {
  local: string;
  path: string;
  mode: SyncMode;
  folders?: string[];
}

export interface CloudFolderItem {
  name: string;
  path: string;
}

export interface FoldersResult {
  items: CloudFolderItem[];
  total: number;
}

export interface OssStoreSummary {
  bucket: string;
  region: string;
  status: string;
  busy: boolean;
  mappings: number;
}

export interface AppState {
  connected: boolean;
  config: OssConfig;
  stores: OssStoreSummary[];
  tags: Tag[];
  mappings: Mapping[];
  status: string;
  busy: boolean;
}

export type ListScope = 'all' | 'recent' | 'tag';
export type SortField = 'name' | 'type' | 'modified' | 'size';
export type FolderIconName = 'folder' | 'star' | 'image' | 'archive' | 'code';
export type ViewMode = 'list' | 'tiles';
export type ActiveSection = 'all' | 'recent' | 'tag' | 'sync' | 'git' | 'project' | 'notes' | 'trash' | 'settings';

export interface Entry {
  path: string;
  name: string;
  folder: boolean;
  size: number;
  modified: string;
  color: string;
  icon: string;
  tags: string[];
  local: boolean;
  mapped: boolean;
  syncStatus: string;
  localOnly: boolean;
  gitBranch?: string;
  gitRoot?: string;
  projectRoot?: string;
  projectPath?: string;
}

export type GitSyncMode = 'manual' | 'smart' | 'draft' | 'push' | 'auto';
export type AccountProvider = 'github' | 'gitlab' | 'gitee' | 'custom';
export type AccountAuth = 'gcm' | 'token' | 'ssh';

export interface Account {
  id: string;
  label: string;
  provider: AccountProvider;
  server: string;
  login: string;
  author: string;
  email: string;
  sshKey: string;
  managedSsh: boolean;
  mode: GitSyncMode;
  draftBucket: string;
  vaultBucket: string;
  auth: AccountAuth;
}

export interface SaveAccountParams extends Account {
  token: string;
}

export interface GitRemoteTarget {
  name: string;
  url: string;
  accountId: string;
}

export interface GitRepo {
  path: string;
  name: string;
  branch: string;
  remote: string;
  remoteName: string;
  accountId: string;
  targets: GitRemoteTarget[];
  inherited: boolean;
  draftBucket: string;
  mode: GitSyncMode;
  trusted: boolean;
  changed: number;
  ahead: number;
  behind: number;
  error: string;
  color: string;
  tags: string[];
}

export interface GitListResult {
  repos: GitRepo[];
  accounts: Account[];
  stores: string[];
}

export interface GitAccountsResult {
  accounts: Account[];
  stores: string[];
}

export interface GitRemoteRepo {
  name: string;
  private: boolean;
  branch: string;
}

export interface GitChangeItem {
  file: string;
  status: string;
  allowed: boolean;
}

export interface GitDraftItem {
  id: string;
  source: string;
  branch: string;
  device: string;
  time: string;
}

export interface ListParams {
  path: string;
  scope: ListScope;
  query: string;
  tagId: string;
  sort: SortField;
  desc: boolean;
  offset: number;
  limit: number;
  reveal?: string;
}

export interface ListResult {
  items: Entry[];
  total: number;
  offset?: number;
}

export interface ConnectParams {
  bucket: string;
  region: string;
  endpoint: string;
  keyId: string;
  secret: string;
}

export interface PreviewResult {
  kind: 'image' | 'text' | 'pdf';
  data: string;
}

export interface VersionItem {
  id: string;
  modified: string;
  size: number;
}

export interface NavLocation {
  section: ActiveSection;
  path: string;
  tagId: string;
  projectRoot?: string;
  query?: string;
  selectedPaths?: string[];
  scrollTop?: number;
  anchorOffsetTop?: number;
}

export interface ClipboardState {
  mode: 'copy' | 'move';
  entries: Entry[];
}

export interface ErrorRecord {
  id: number;
  time: string;
  actionLabel: string;
  message: string;
  retry?: () => Promise<void>;
}

export interface ToastMessage {
  id: number;
  kind: 'info' | 'success' | 'error';
  text: string;
}

export const FOLDER_ICONS: ReadonlyArray<{ value: FolderIconName; label: string }> = [
  { value: 'folder', label: '默认' },
  { value: 'star', label: '星标' },
  { value: 'image', label: '素材' },
  { value: 'archive', label: '归档' },
  { value: 'code', label: '代码' }
];

export const FOLDER_COLOR_PRESETS: ReadonlyArray<{ value: string; label: string }> = [
  { value: '', label: '默认蓝' },
  { value: '#4DA3FF', label: '天蓝' },
  { value: '#FB9B4A', label: '暖橙' },
  { value: '#5CC16B', label: '青绿' },
  { value: '#14B8A6', label: '青碧' },
  { value: '#8B5CF6', label: '紫罗兰' },
  { value: '#EF5350', label: '珊瑚红' },
  { value: '#64748B', label: '石板灰' }
];

export const TAG_COLOR_PRESETS: ReadonlyArray<string> = [
  '#EF4444',
  '#F59E0B',
  '#8B5CF6',
  '#06B6D4',
  '#10B981',
  '#3B82F6',
  '#EC4899',
  '#64748B'
];
