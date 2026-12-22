import type { ServiceArchitecture } from '../api';
import { IS_MAC } from '../utils/platform';
import { previewBi, type Fixture } from './fixture';

export function goArchitecture({ sid, svc, now, buildTool }: Fixture): ServiceArchitecture {
  const name = svc?.name ?? 'notify-api';
  const rootDir = svc?.working_dir ?? (IS_MAC ? '/Users/dev/work/mall-stack/notify' : 'E:\\work\\mall-stack\\notify');
  const sep = rootDir.includes('\\') && !rootDir.includes('/') ? '\\' : '/';
  const binName = IS_MAC ? name : `${name}.exe`;
  return {
    service_id: sid,
    detected_app_name: name,
    name_source: 'go.mod',
    main_class: svc?.command ?? 'go run ./cmd/api',
    main_class_file: null,
    context_path: null,
    active_profiles: [],
    config_files: ['go.mod', 'configs/config.yaml'],
    build_tool_label: buildTool,
    architecture_pattern: previewBi('Gin · Go HTTP 服务', 'Gin · Go HTTP Service'),
    root_dir: rootDir,
    modules: [
      {
        id: name,
        name,
        rel_path: svc?.module_name || 'cmd/api',
        abs_path: `${rootDir}${sep}cmd${sep}api`,
        role: 'entry',
        role_label: previewBi('Go 服务', 'Go Service'),
        is_current: true,
        is_runnable: true,
        main_class: svc?.command ?? 'go run ./cmd/api',
        source_files: 24,
        has_build_output: true,
        modified_after_start: false,
        last_modified_at: now,
        depends_on: [],
      },
    ],
    edges: [],
    external_components: [
      { kind: 'cache', name: 'Redis', target: '127.0.0.1:6379', source: 'go.mod' },
      { kind: 'database', name: 'GORM', target: null, source: 'go.mod' },
    ],
    directory_tree: [
      {
        name: 'cmd',
        rel_path: 'cmd',
        abs_path: `${rootDir}${sep}cmd`,
        is_dir: true,
        badge: previewBi('Go 服务', 'Go Service'),
        highlight: true,
        children: [
          {
            name: 'api',
            rel_path: 'cmd/api',
            abs_path: `${rootDir}${sep}cmd${sep}api`,
            is_dir: true,
            badge: previewBi('入口', 'Entrypoint'),
            highlight: true,
            children: [],
          },
        ],
      },
      {
        name: 'configs',
        rel_path: 'configs',
        abs_path: `${rootDir}${sep}configs`,
        is_dir: true,
        badge: previewBi('配置', 'Config'),
        highlight: false,
        children: [],
      },
      {
        name: 'go.mod',
        rel_path: 'go.mod',
        abs_path: `${rootDir}${sep}go.mod`,
        is_dir: false,
        badge: previewBi('构建', 'Build'),
        highlight: false,
        children: [],
      },
    ],
    latest_artifact: {
      name: binName,
      path: `${rootDir}${sep}bin${sep}${binName}`,
      size_mb: 14.8,
      updated_at: now,
      is_newer_than_start: false,
    },
    sibling_service_links: [],
  };
}
