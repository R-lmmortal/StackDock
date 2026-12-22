import { version as appVersion } from '../../package.json';
import type {
  BundleExportReport,
  BundleImportPreview,
  BundleImportResult,
  Project,
  ProjectCreateIn,
  ProjectRescanResult,
  ProjectUpdateIn,
  Service,
  ServiceCreateIn,
  ServiceUpdateIn,
  ScanResult,
  Workflow,
  LaunchPlan,
} from '../api';
import { previewState, emitPreview, pushPreviewActivity, workflows } from './state';
import type { PreviewHandlers } from './state';
import { previewPlan } from './plan';
import { previewBi } from './fixture';
import { t } from '../i18n';
export const projects: PreviewHandlers = {
  get_workflow({ args }) {
    return (
      workflows.get(String(args?.project)) ?? {
        sets: {},
        requires: {},
        external: [],
        environments: {},
        active: '',
        retries: {},
        probes: {},
      }
    );
  },
  save_workflow({ args }) {
    workflows.set(String(args?.project), args?.workflow as Workflow);
    return undefined;
  },
  async get_launch_plan({ args, previewCall }) {
    const project = previewState.projects.find((p) => p.id === args?.project);
    if (!project) throw new Error(t('plan.invalid'));
    const flow = await previewCall<Workflow>('get_workflow', { project: project.id });
    return previewPlan(
      previewState.services.filter((s) => s.project_id === project.id),
      flow,
      args?.name as string | null,
      project.wait_for_port_ready,
      Boolean(args?.check),
    );
  },
  async start_project({ args, previewCall }) {
    const plan = await previewCall<LaunchPlan>('get_launch_plan', { project: args?.projectId });
    const project_id = String(args?.projectId);
    const launch = async () => {
      for (const [index, tier] of plan.tiers.entries()) {
        previewState.launches = [
          {
            project_id,
            tier: index + 1,
            total: plan.tiers.length,
            services: tier.map(
              (row) => previewState.services.find((s) => s.id === row.id)?.name ?? row.id,
            ),
            queued: plan.tiers.slice(index + 1).flatMap((later) => later.map((row) => row.id)),
            waiting: null,
          },
        ];
        emitPreview('launch-progress');
        for (const { id } of tier) {
          const status = previewState.snapshots.get(id)?.status;
          if (status !== 'running' && status !== 'starting')
            await previewCall('start_service', { id });
        }
        if (index + 1 < plan.tiers.length) await new Promise((done) => setTimeout(done, 3500));
      }
      previewState.launches = [];
      emitPreview('launch-progress');
    };
    void launch();
    return Array.from(previewState.snapshots.values());
  },
  async run_set({ args, previewCall }) {
    const plan = await previewCall<LaunchPlan>('get_launch_plan', args);
    const ids = plan.tiers.flat().map((row) => row.id);
    if (args?.action === 'stop') ids.reverse();
    for (const id of ids) {
      if (args?.action === 'start' && previewState.snapshots.get(id)?.status === 'running')
        continue;
      await previewCall(args?.action + '_service', { id });
    }
    return undefined;
  },
  diagnose_service() {
    return [];
  },
  get_overview() {
    let running = 0;
    let crashed = 0;
    let totalMem = 0;
    for (const snap of previewState.snapshots.values()) {
      if (snap.status === 'running' || snap.status === 'starting') {
        running++;
        totalMem += snap.memory_mb ?? 0;
      }
      if (snap.status === 'crashed') crashed++;
    }
    return {
      total_projects: previewState.projects.length,
      total_services: previewState.services.length,
      running_services: running,
      crashed_services: crashed,
      total_memory_mb: Math.round(totalMem * 10) / 10,
      total_jdks: previewState.toolchains.filter((t) => t.kind === 'jdk').length,
      total_toolchains: previewState.toolchains.length,
      total_secrets: previewState.secrets.size,
      app_version: appVersion,
      data_dir: 'C:\\Users\\dev\\AppData\\Local\\venustar\\stackdock\\data',
      recent_logs: [...previewState.activity],
    };
  },
  list_projects() {
    return [...previewState.projects];
  },
  create_project({ args, now }) {
    const input = args?.input as ProjectCreateIn;
    const proj: Project = {
      id: crypto.randomUUID(),
      name: input.name.trim(),
      root_dir: input.root_dir ?? '',
      default_jdk_id: input.default_jdk_id ?? null,
      default_maven_id: input.default_maven_id ?? null,
      default_gradle_id: input.default_gradle_id ?? null,
      default_node_id: input.default_node_id ?? null,
      default_python_id: input.default_python_id ?? null,
      default_go_id: input.default_go_id ?? null,
      wait_for_port_ready: input.wait_for_port_ready ?? false,
      notes: input.notes ?? '',
      sort_order: input.sort_order ?? previewState.projects.length,
      created_at: now,
      updated_at: now,
    };
    previewState.projects.push(proj);
    pushPreviewActivity('info', 'project', t('preview.createdProject', { name: proj.name }));
    emitPreview('state-changed');
    return proj;
  },
  update_project({ args, now }) {
    const id = args?.id as string;
    const input = args?.input as ProjectUpdateIn;
    const p = previewState.projects.find((x) => x.id === id);
    if (!p) throw new Error(t('preview.projectNotFound'));
    Object.assign(p, input, { updated_at: now });
    emitPreview('state-changed');
    return { ...p };
  },
  delete_project({ args }) {
    const id = args?.id as string;
    previewState.projects = previewState.projects.filter((p) => p.id !== id);
    previewState.services = previewState.services.filter((s) => s.project_id !== id);
    emitPreview('state-changed');
    return undefined;
  },
  list_services({ args }) {
    const pid = args?.projectId as string | undefined;
    return pid
      ? previewState.services.filter((s) => s.project_id === pid)
      : [...previewState.services];
  },
  create_service({ args, now }) {
    const input = args?.input as ServiceCreateIn;
    const svc: Service = {
      id: crypto.randomUUID(),
      project_id: input.project_id,
      name: input.name.trim(),
      kind: input.kind,
      root_dir: input.root_dir,
      working_dir: input.working_dir || input.root_dir,
      module_name: input.module_name ?? '',
      command: input.command,
      pre_command: input.pre_command ?? '',
      jdk_id: input.jdk_id ?? null,
      runtime_id: input.runtime_id ?? null,
      jvm_args: input.jvm_args ?? '',
      spring_profile: input.spring_profile ?? '',
      env_json: input.env_json ?? '{}',
      expected_port: input.expected_port ?? null,
      auto_start_order: input.auto_start_order ?? 0,
      auto_build_before_start: input.auto_build_before_start ?? false,
      sort_order: input.sort_order ?? previewState.services.length,
      created_at: now,
      updated_at: now,
    };
    previewState.services.push(svc);
    emitPreview('state-changed');
    return svc;
  },
  async batch_create_services({ args, previewCall }) {
    const inputs = (args?.inputs as ServiceCreateIn[]) ?? [];
    const created: Service[] = [];
    for (const inp of inputs) {
      created.push(await previewCall<Service>('create_service', { input: inp }));
    }
    return created;
  },
  update_service({ args, now }) {
    const id = args?.id as string;
    const input = args?.input as ServiceUpdateIn;
    const s = previewState.services.find((x) => x.id === id);
    if (!s) throw new Error(t('preview.serviceNotFound'));
    Object.assign(s, input, { updated_at: now });
    emitPreview('state-changed');
    return { ...s };
  },
  delete_service({ args }) {
    const id = args?.id as string;
    previewState.services = previewState.services.filter((s) => s.id !== id);
    previewState.snapshots.delete(id);
    emitPreview('state-changed');
    return undefined;
  },
  scan_directory({ args }) {
    const path = (args?.path as string) || 'E:\\work\\demo';
    return {
      suggested_project_name: path.split(/[\\/]/).filter(Boolean).pop() || 'demo',
      root_dir: path,
      candidates: [
        {
          name: 'demo-web',
          kind: 'node',
          root_dir: `${path}\\frontend`,
          working_dir: `${path}\\frontend`,
          module_name: 'frontend',
          command: 'pnpm run dev',
          pre_command: 'pnpm install',
          expected_port: 5173,
          description: 'Node.js (pnpm · script: dev)',
          recommended: true,
          runtime_id: null,
        },
        {
          name: 'demo-gateway',
          kind: 'java_maven',
          root_dir: `${path}\\backend`,
          working_dir: `${path}\\backend`,
          module_name: 'gateway',
          command: 'mvnw.cmd -pl gateway spring-boot:run',
          pre_command: 'mvnw.cmd -pl gateway -am install -DskipTests',
          expected_port: 8080,
          description: previewBi(
            'Maven 多模块 · Spring Boot (gateway)',
            'Maven multi-module · Spring Boot (gateway)',
          ),
          recommended: true,
          runtime_id: null,
        },
      ],
      warnings: [],
    } satisfies ScanResult;
  },
  rescan_project({ args }) {
    const projectId = String(args?.projectId ?? '');
    const project = previewState.projects.find((p) => p.id === projectId);
    if (!project) throw new Error(t('preview.projectNotFound'));
    const scanDir = String(args?.overrideDir || project.root_dir || 'E:\\work\\demo');
    const existing = previewState.services.filter((s) => s.project_id === projectId);
    return {
      project_id: project.id,
      project_name: project.name,
      scan_dir: scanDir,
      warnings: [],
      added: [
        {
          name: 'analytics-worker',
          kind: 'python',
          root_dir: `${scanDir}\\analytics`,
          working_dir: `${scanDir}\\analytics`,
          module_name: 'analytics',
          command: 'uvicorn app.main:app --reload --port 8092',
          pre_command: '',
          expected_port: 8092,
          description: 'Python · FastAPI / Uvicorn (Conda: shop)',
          recommended: true,
          runtime_id: null,
        },
        {
          name: 'notify-api',
          kind: 'go',
          root_dir: scanDir,
          working_dir: `${scanDir}\\notify`,
          module_name: 'notify/cmd/api',
          command: 'go run ./cmd/api',
          pre_command: '',
          expected_port: 8093,
          description: 'Go · Gin (go run ./cmd/api)',
          recommended: true,
          runtime_id: null,
        },
      ],
      changed: existing.slice(0, 1).map((svc) => ({
        service_id: svc.id,
        service_name: svc.name,
        candidate: {
          name: svc.name,
          kind: svc.kind,
          root_dir: svc.root_dir,
          working_dir: svc.working_dir,
          module_name: svc.module_name,
          command: svc.command,
          pre_command: svc.pre_command,
          expected_port: (svc.expected_port ?? 8080) + 1,
          description: svc.kind,
          recommended: true,
          runtime_id: null,
        },
        diffs: [
          {
            field: 'expected_port',
            current: svc.expected_port ? String(svc.expected_port) : '',
            scanned: String((svc.expected_port ?? 8080) + 1),
          },
        ],
      })),
      unchanged: existing.slice(1).map((svc) => ({
        service_id: svc.id,
        service_name: svc.name,
        candidate: {
          name: svc.name,
          kind: svc.kind,
          root_dir: svc.root_dir,
          working_dir: svc.working_dir,
          module_name: svc.module_name,
          command: svc.command,
          pre_command: svc.pre_command,
          expected_port: svc.expected_port,
          description: svc.kind,
          recommended: true,
          runtime_id: null,
        },
      })),
      missing: [],
    } satisfies ProjectRescanResult;
  },
  export_project_bundle({ args }) {
    const projectId = String(args?.projectId ?? '');
    const targetPath = String(args?.targetPath ?? 'project.stackdock.json');
    const svcs = previewState.services.filter((s) => s.project_id === projectId);
    const wf = workflows.get(projectId);
    return {
      path: targetPath,
      service_count: svcs.length,
      set_count: Object.keys(wf?.sets ?? {}).length,
      env_count: Object.keys(wf?.environments ?? {}).length,
      redacted_keys: args?.redactSensitive === false ? [] : ['gateway.DB_PASSWORD'],
      warnings: [],
    } satisfies BundleExportReport;
  },
  preview_project_bundle() {
    return {
      schema_version: 1,
      project_name: 'Demo Imported Stack',
      notes: 'Exported from StackDock bundle',
      service_count: 2,
      set_count: 1,
      env_count: 1,
      probe_count: 1,
      services: [
        {
          name: 'gateway',
          kind: 'java_maven',
          working_rel: '.',
          command: 'mvnw.cmd -pl gateway spring-boot:run',
          expected_port: 8080,
        },
        {
          name: 'admin-web',
          kind: 'node',
          working_rel: 'frontend',
          command: 'pnpm run dev',
          expected_port: 5173,
        },
      ],
      toolchain_matches: [
        {
          target: 'project.jdk',
          kind: 'jdk',
          requested: 'Temurin 21 (21.0.4)',
          matched_name: previewState.toolchains.find((tc) => tc.kind === 'jdk')?.name ?? null,
        },
      ],
      missing_secrets: ['STRIPE_SK'],
      warnings: [],
    } satisfies BundleImportPreview;
  },
  async import_project_bundle({ args, previewCall }) {
    const targetRootDir = String(args?.targetRootDir ?? 'E:\\work\\imported');
    const name = String(args?.projectNameOverride || 'Demo Imported Stack');
    const project = await previewCall<Project>('create_project', {
      input: { name, root_dir: targetRootDir },
    });
    const svc = await previewCall<Service>('create_service', {
      input: {
        project_id: project.id,
        name: 'gateway',
        kind: 'java_maven',
        root_dir: targetRootDir,
        working_dir: targetRootDir,
        module_name: 'gateway',
        command: 'mvnw.cmd -pl gateway spring-boot:run',
        expected_port: 8080,
      },
    });
    return {
      project,
      services: [svc],
      missing_secrets: ['STRIPE_SK'],
      warnings: [],
    } satisfies BundleImportResult;
  },
};
