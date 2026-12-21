/** Icon for a detected external component (database, cache, MQ, ...). */
import {
  Box,
  Database,
  Globe,
  HardDrive,
  MessageSquare,
  Radio,
  Search,
  Shield,
  Zap,
} from 'lucide-react';

export function ExternalIcon({ kind }: { kind: string }) {
  const cls = 'h-3.5 w-3.5 shrink-0';
  switch (kind) {
    case 'database':
      return <Database className={`${cls} text-[var(--ds-accent-text)]`} />;
    case 'cache':
      return <Zap className={`${cls} text-[var(--ds-warn-text)]`} />;
    case 'registry':
      return <Radio className={`${cls} text-[var(--ds-ok-text)]`} />;
    case 'mq':
      return <MessageSquare className={`${cls} text-[var(--ds-accent-text)]`} />;
    case 'search':
      return <Search className={`${cls} text-[var(--ds-warn-text)]`} />;
    case 'storage':
      return <HardDrive className={`${cls} text-[var(--ds-fg-2)]`} />;
    case 'proxy':
      return <Globe className={`${cls} text-[var(--ds-ok-text)]`} />;
    case 'auth':
      return <Shield className={`${cls} text-[var(--ds-danger-text)]`} />;
    default:
      return <Box className={`${cls} text-[var(--ds-fg-2)]`} />;
  }
}
