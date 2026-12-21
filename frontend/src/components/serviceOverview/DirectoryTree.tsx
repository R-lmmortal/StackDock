/** Collapsible reference directory tree. */
import React from 'react';
import {
  ChevronDown,
  ChevronRight,
  ExternalLink,
  FileCode2,
  Folder,
  FolderOpen,
} from 'lucide-react';
import { type DirectoryNode } from '../../api';
import { t } from '../../i18n';

export function DirectoryTreeItem({
  node,
  depth,
  onOpenDir,
}: {
  node: DirectoryNode;
  depth: number;
  onOpenDir: (path: string) => void;
}) {
  const defaultOpen =
    node.highlight || (depth === 0 && (Boolean(node.badge) || node.name.toLowerCase() === 'src'));
  const [open, setOpen] = React.useState(defaultOpen);
  const hasChildren = node.is_dir && node.children.length > 0;

  return (
    <div>
      <div
        style={{ paddingLeft: `${depth * 14 + 8}px` }}
        className={`group flex h-[27px] items-center justify-between gap-2 rounded-sm pr-2 text-xs transition-colors ${
          node.highlight
            ? 'bg-[var(--ds-accent-soft)]/70 font-medium text-[var(--ds-fg)]'
            : 'text-[var(--ds-fg-2)] [@media(hover:hover)]:hover:bg-[var(--ds-hover)]'
        }`}
      >
        <button
          type="button"
          onClick={() => {
            if (hasChildren) setOpen((v) => !v);
            else if (node.is_dir) onOpenDir(node.abs_path);
          }}
          className="flex min-w-0 flex-1 items-center gap-1.5 text-left cursor-pointer"
        >
          {hasChildren ? (
            open ? (
              <ChevronDown className="h-3 w-3 shrink-0 text-[var(--ds-fg-3)]" />
            ) : (
              <ChevronRight className="h-3 w-3 shrink-0 text-[var(--ds-fg-3)]" />
            )
          ) : (
            <span className="w-3 shrink-0" />
          )}
          {node.is_dir ? (
            open ? (
              <FolderOpen className="h-3.5 w-3.5 shrink-0 text-[var(--ds-accent-text)]" />
            ) : (
              <Folder className="h-3.5 w-3.5 shrink-0 text-[var(--ds-fg-3)]" />
            )
          ) : (
            <FileCode2 className="h-3.5 w-3.5 shrink-0 text-[var(--ds-fg-3)]" />
          )}
          <span className="truncate font-mono-code text-xs">{node.name}</span>
          {node.badge && (
            <span
              className={`shrink-0 rounded-sm px-1.5 py-[1px] text-2xs font-medium ${
                node.highlight
                  ? 'bg-[var(--ds-accent)]/20 text-[var(--ds-accent-text)]'
                  : 'bg-[var(--ds-surface)] text-[var(--ds-fg-3)]'
              }`}
            >
              {node.badge}
            </span>
          )}
        </button>

        {node.is_dir && (
          <button
            type="button"
            onClick={() => onOpenDir(node.abs_path)}
            title={t('common.openDir')}
            className="hidden h-5 w-5 shrink-0 items-center justify-center rounded-sm text-[var(--ds-fg-3)] [@media(hover:hover)]:group-hover:inline-flex [@media(hover:hover)]:hover:bg-[var(--ds-active)] [@media(hover:hover)]:hover:text-[var(--ds-fg)] cursor-pointer"
          >
            <ExternalLink className="h-3 w-3" />
          </button>
        )}
      </div>

      {hasChildren && open && (
        <div>
          {node.children.map((child) => (
            <DirectoryTreeItem
              key={child.rel_path}
              node={child}
              depth={depth + 1}
              onOpenDir={onOpenDir}
            />
          ))}
        </div>
      )}
    </div>
  );
}
