import React from 'react';
import { splitBounds, treeWidth } from './layout';
import { useI18n } from '../../i18n';
import { readStored, writeStored } from '../../utils/storage';

const KEY_STEP = 12;
const WIDTH_KEY = 'ds-tree-width';

function readWidth() {
  const saved = Number(readStored(WIDTH_KEY));
  return saved > 0 ? saved : undefined;
}

function useWidth(ref: React.RefObject<HTMLDivElement | null>) {
  const [space, setSpace] = React.useState(0);
  React.useLayoutEffect(() => {
    const el = ref.current!;
    const measure = () => setSpace(el.clientWidth);
    measure();
    const observer = new ResizeObserver(measure);
    observer.observe(el);
    return () => observer.disconnect();
  }, [ref]);
  return space;
}

export function DockSplit({ children, focused }: { children: React.ReactNode; focused: boolean }) {
  const { t } = useI18n();
  const root = React.useRef<HTMLDivElement>(null);
  const space = useWidth(root);
  const [size, setSize] = React.useState(readWidth);
  const width = treeWidth(space, size);
  const { min, max } = splitBounds(space);
  const update = (value?: number) => {
    const next = value === undefined ? undefined : treeWidth(space, value);
    setSize(next);
    writeStored(WIDTH_KEY, next === undefined ? null : String(Math.round(next)));
  };
  const keys = dividerKeys(width, { min, max });
  return (
    <div
      ref={root}
      data-focused={focused}
      className="dock-split"
      style={{ '--tree-width': width + 'px' } as React.CSSProperties}
    >
      {children}
      <div
        className="dock-divider"
        role="separator"
        aria-label={t('dock.splitAria')}
        aria-orientation="vertical"
        aria-valuemin={min}
        aria-valuemax={max}
        aria-valuenow={width}
        aria-controls="service-tree"
        tabIndex={0}
        title={t('dock.splitTitle')}
        onDoubleClick={() => update()}
        onPointerDown={(e) => {
          if (e.button === 0) e.currentTarget.setPointerCapture(e.pointerId);
        }}
        onPointerMove={(e) => {
          if (e.currentTarget.hasPointerCapture(e.pointerId)) {
            update(e.clientX - root.current!.getBoundingClientRect().left);
          }
        }}
        onKeyDown={(e) => {
          if (!Object.hasOwn(keys, e.key)) return;
          e.preventDefault();
          update(keys[e.key]);
        }}
      />
    </div>
  );
}

function dividerKeys(width: number, { min, max }: ReturnType<typeof splitBounds>) {
  const keys: Record<string, number | undefined> = {
    ArrowLeft: width - KEY_STEP,
    ArrowRight: width + KEY_STEP,
    Home: min,
    End: max,
    Enter: undefined,
  };
  return keys;
}
