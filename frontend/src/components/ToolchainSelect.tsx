import type { Toolchain } from '../api';
import { toolchainOptions } from '../utils/runtimes';
import { SelectField } from './UiPrimitives';

/** Picks one registered toolchain; the empty value inherits. */
export function ToolchainSelect({
  value,
  onChange,
  toolchains,
  inherit,
}: {
  value: string;
  onChange: (id: string) => void;
  toolchains: Toolchain[];
  inherit: string;
}) {
  return (
    <SelectField value={value} onChange={(e) => onChange(e.target.value)}>
      <option value="">{inherit}</option>
      {toolchainOptions(toolchains).map((option) => (
        <option key={option.id} value={option.id}>
          {option.label}
        </option>
      ))}
    </SelectField>
  );
}
