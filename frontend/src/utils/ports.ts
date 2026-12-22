import type { PortEntry, Service } from '../api';

/** A port one of the services expects, held by a process StackDock did not start. */
export function isConflict(entry: PortEntry): boolean {
  return !entry.managed_service_id && entry.expected_by_services.length > 0;
}

/** Conflicts worth reporting: not those where every service may use an external process. */
export function unexpectedConflicts(
  entries: PortEntry[],
  services: Pick<Service, 'id' | 'expected_port'>[],
  external: Set<string>,
): PortEntry[] {
  return entries.filter(
    (entry) =>
      isConflict(entry) &&
      services.some((s) => s.expected_port === entry.port && !external.has(s.id)),
  );
}
