import type { Account, AccountAuth, AccountProvider, GitSyncMode } from '../types';

export const PROVIDER_OPTIONS: ReadonlyArray<{
  value: AccountProvider;
  label: string;
  fixedServer?: string;
  defaultServer: string;
}> = [
  { value: 'github', label: 'GitHub', fixedServer: 'https://github.com', defaultServer: 'https://github.com' },
  { value: 'gitlab', label: 'GitLab / 自建', defaultServer: 'https://gitlab.com' },
  { value: 'gitee', label: 'Gitee', fixedServer: 'https://gitee.com', defaultServer: 'https://gitee.com' },
  { value: 'custom', label: '自定义 Git', defaultServer: '' }
];

export function providerLabel(provider: AccountProvider): string {
  switch (provider) {
    case 'github':
      return 'GitHub';
    case 'gitlab':
      return 'GitLab';
    case 'gitee':
      return 'Gitee';
    case 'custom':
      return '自定义';
  }
}

export function authLabel(auth: AccountAuth): string {
  switch (auth) {
    case 'gcm':
      return '浏览器 GCM';
    case 'token':
      return '访问令牌';
    case 'ssh':
      return '仅 SSH';
  }
}

export function gitModeLabel(mode: GitSyncMode): string {
  switch (mode) {
    case 'manual':
      return '手动';
    case 'smart':
      return '智能';
    case 'draft':
      return '草稿';
    case 'push':
      return '自动推送';
    case 'auto':
      return '自动草稿';
    default:
      return '草稿';
  }
}

export function isOutboundGitMode(mode: GitSyncMode): boolean {
  return mode === 'push' || mode === 'auto';
}

export function canUseAccountApi(account: Account | null | undefined): boolean {
  if (!account) return false;
  return account.provider !== 'custom' && account.auth !== 'ssh';
}

export function accountDisplayName(account: Account): string {
  if (account.label.trim()) return account.label.trim();
  if (account.login.trim()) return `${providerLabel(account.provider)} · @${account.login.trim()}`;
  return providerLabel(account.provider);
}

export function accountShortTag(account: Account): string {
  const name = account.label.trim() || (account.login.trim() ? `@${account.login.trim()}` : providerLabel(account.provider));
  return name;
}

export function serverHostLabel(server: string): string {
  const s = (server || '').trim();
  if (!s) return '';
  return s.replace(/^https?:\/\//i, '').replace(/\/+$/, '');
}
