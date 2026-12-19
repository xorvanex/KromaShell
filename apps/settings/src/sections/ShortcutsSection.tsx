import { CommandShortcuts } from "../components/CommandShortcuts";
import type { Config } from "../lib/config";
import { Card, Row, Select } from "../components/controls";
import type { Texts } from "../lib/i18n";
import { showShortcut } from "../lib/shortcuts";
import type { ChangeConfig } from "../lib/types";

const HOTKEYS = ["super", "alt+space", "ctrl+space", "none"] as const;

/** The choices, with one written by hand in `shell.json` too. */
const withCurrent = (options: readonly string[], current: string) =>
  options.includes(current) ? options : [current, ...options];

export function ShortcutsSection({ t, config, change }: { t: Texts; config: Config; change: ChangeConfig }) {
  const hotkeyLabel = (value: string) =>
    value === "super" ? t.hotkeySuper : value === "none" ? t.hotkeyNone : showShortcut(value);
  return <>
    <Card id="shortcut-main" title={t.navShortcuts}>
      <Row label={t.launcher}>
        <Select label={t.launcher} value={config.launcher.hotkey}
          options={withCurrent(HOTKEYS, config.launcher.hotkey).map((value) => ({ value, label: hotkeyLabel(value) }))}
          onChange={(hotkey) => change({ launcher: { hotkey } })} />
      </Row>
      <Row label={t.session}>
        <Select label={t.session} value={config.session.hotkey}
          options={withCurrent(["ctrl+alt+end", "ctrl+alt+home", "none"], config.session.hotkey).map((value) => ({ value, label: hotkeyLabel(value) }))}
          onChange={(hotkey) => change({ session: { hotkey } })} />
      </Row>
    </Card>
    <CommandShortcuts t={t} config={config} change={change} />
  </>;
}
