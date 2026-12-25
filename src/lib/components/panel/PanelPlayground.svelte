<!--
  SPDX-License-Identifier: GPL-3.0-or-later
  Copyright (C) 2026 Marc Hoffmann (b14ckyy)
-->

<script lang="ts">
  // Sample panel (DEV_MODE rail entry): shell variants and the standard controls at their standard heights,
  // to compare with a real panel.
  import PanelShell, { type PanelVariant } from './PanelShell.svelte';
  import Button from './Button.svelte';
  import SegmentedToggle from './SegmentedToggle.svelte';
  import Toggle from './Toggle.svelte';
  import Foldout from './Foldout.svelte';
  import HoldToConfirm from './HoldToConfirm.svelte';
  import Dialog from './Dialog.svelte';
  import Confirmation from './Confirmation.svelte';
  import FormDialog from './FormDialog.svelte';
  import type { DialogOption } from './DialogButtonRow.svelte';
  import ProgressBar from './ProgressBar.svelte';
  import ProgressNotice from './ProgressNotice.svelte';
  import NumberStepper from '$lib/components/NumberStepper.svelte';

  let { initial = 'compact', label = 'Panel' }:
    { initial?: PanelVariant; label?: string } = $props();

  // svelte-ignore state_referenced_locally
  let variant = $state<PanelVariant>(initial);
  // Re-sync to the tab's initial on a rail switch (the shell persists, so width/height/top animate); the
  // switcher below overrides locally until the next tab switch.
  $effect(() => { variant = initial; });

  const variants: PanelVariant[] = ['info', 'compact', 'advanced', 'wide-compact', 'fullscreen'];

  let segVal = $state('rec'); // segmented-toggle demo
  let togVal = $state(true); // toggle demo
  let numVal = $state(50);
  let wide = $state(false);
  let dialog = $state<'framed' | 'plain' | null>(null);

  interface CfCase {
    name: string;
    title: string;
    message: string;
    options?: DialogOption[];
    checkbox?: { label: string; checked?: boolean };
  }
  const cfCases: CfCase[] = [
    { name: 'Info only', title: 'Mission saved', message: 'The mission was saved to the library.' },
    {
      name: 'Question',
      title: 'Upload mission?',
      message: 'The mission on the flight controller will be replaced by the planned one.',
      options: [{ label: 'Cancel', value: 'cancel', side: 'left' }, { label: 'Upload', value: 'upload', variant: 'data' }],
    },
    {
      name: 'Destructive',
      title: 'Delete flight?',
      message: 'The flight and its recorded telemetry are removed from the logbook.\nThis cannot be undone.',
      options: [{ label: 'Cancel', value: 'cancel', side: 'left' }, { label: 'Delete', value: 'delete', variant: 'danger' }],
    },
    {
      name: 'Warning + main',
      title: 'Map layer exists',
      message: 'A map layer with this name exists already. Replace its content or add the new features to it?',
      options: [
        { label: 'Cancel', value: 'cancel', side: 'left' },
        { label: 'Replace Map Layer', value: 'replace', variant: 'warning' },
        { label: 'Add to Map Layer', value: 'add', variant: 'data' },
      ],
    },
    {
      name: 'Three options',
      title: 'Unsaved changes',
      message: 'The mission has changes that are not saved yet.',
      options: [
        { label: 'Cancel', value: 'cancel', side: 'left' },
        { label: 'Discard', value: 'discard', variant: 'danger', side: 'left' },
        { label: 'Save as Copy', value: 'copy' },
        { label: 'Save', value: 'save', variant: 'data' },
      ],
    },
    {
      name: 'Checkbox',
      title: 'Delete vehicle?',
      message: 'The vehicle is removed from the vehicle list.',
      checkbox: { label: 'Also delete its flights' },
      options: [{ label: 'Cancel', value: 'cancel', side: 'left' }, { label: 'Delete', value: 'delete', variant: 'danger' }],
    },
    {
      name: 'Long text',
      title: 'Firmware not supported',
      message:
        'The connected flight controller runs a firmware version that this release does not support. ' +
        'Some functions may be missing or behave differently than described in the documentation.\n\n' +
        'Update the firmware with the INAV Configurator before you fly. Telemetry, missions and the ' +
        'logbook stay available, but parameters that the firmware does not report are shown as empty.\n\n' +
        'This text is long on purpose: it must exceed four lines so the text block scrolls while the ' +
        'title and the buttons stay where they are.',
      options: [
        { label: 'Disconnect', value: 'disconnect', side: 'left' },
        { label: 'Continue', value: 'continue', variant: 'data' },
      ],
    },
    {
      name: 'Long German labels',
      title: 'Aufnahme läuft',
      message: 'Der Flug wird gerade aufgezeichnet. Was soll mit der laufenden Aufnahme passieren?',
      options: [
        { label: 'Aufnahme verwerfen', value: 'discard', variant: 'danger', side: 'left' },
        { label: 'Verbunden bleiben', value: 'stay', variant: 'data', side: 'left' },
        { label: 'Speichern und trennen', value: 'save' },
        { label: 'Flug fortsetzen', value: 'continue' },
      ],
    },
  ];

  let cfOpen = $state.raw<CfCase | null>(null);
  let cfBlocking = $state(true);
  let cfOpenBlocking = $state(true);
  // Stepper mirrors; the applied values change on a step or a committed entry, not per keystroke.
  let cfMaxWEdit = $state(640);
  let cfMaxHEdit = $state(260);
  let cfMaxW = $state(640);
  let cfMaxH = $state(260);
  let cfResult = $state('none yet');

  function cfShow(c: CfCase) {
    cfOpenBlocking = cfBlocking;
    cfOpen = c;
  }

  function cfDone(value: string | null, checked: boolean) {
    cfResult = (value ?? 'closed without a button') + (cfOpen?.checkbox ? `, checkbox ${checked ? 'on' : 'off'}` : '');
    cfOpen = null;
  }

  let fmOpen = $state<'short' | 'long' | null>(null);
  let fmBlocking = $state(true);
  let fmOpenBlocking = $state(true);
  let fmTall = $state(false);
  let fmWEdit = $state(640);
  let fmHEdit = $state(450);
  let fmW = $state(640);
  let fmH = $state(450);
  let fmResult = $state('none yet');
  let fmName = $state('');
  let fmCells = $state(6);
  let fmCapacity = $state(5000);
  let fmWeight = $state(1200);
  let fmGear = $state(false);
  let fmCycles = $state(0);
  let fmHours = $state(0);
  let fmMah = $state(0);
  let fmCharges = $state(0);

  const fmOptions = $derived<DialogOption[]>(
    fmOpen === 'short'
      ? [
          { label: 'Cancel', value: 'cancel', side: 'left' },
          { label: 'Add Usage', value: 'add', variant: 'data', icon: 'add' },
        ]
      : [
          { label: 'Cancel', value: 'cancel', side: 'left' },
          { label: 'Save', value: 'save', variant: 'data', icon: 'save', disabled: !fmName.trim() },
        ],
  );

  function fmSetTall(tall: boolean) {
    fmTall = tall;
    fmW = fmWEdit = tall ? 680 : 640;
  }

  function fmShow(which: 'short' | 'long') {
    fmOpenBlocking = fmBlocking;
    fmOpen = which;
  }

  function fmDone(value: string | null) {
    fmResult = value ?? 'closed without a button';
    fmOpen = null;
  }

  // Progress demo: 12 steps in 6 s. A notice has no button, so every run ends by itself.
  const PR_STEPS = 12;
  let prOpen = $state<'bar' | 'wave' | null>(null);
  let prBlocking = $state(false);
  let prInline = $state(false);
  let prWEdit = $state(380);
  let prW = $state(380);
  let prStep = $state(0);
  let prTimer = 0;

  function prRun(kind: 'bar' | 'wave') {
    clearInterval(prTimer);
    prStep = 0;
    prOpen = kind;
    prTimer = window.setInterval(() => {
      prStep += 1;
      if (prStep > PR_STEPS) {
        clearInterval(prTimer);
        prOpen = null;
      }
    }, 500);
  }

  let prLoop = $state(0);
  $effect(() => {
    const id = window.setInterval(() => { prLoop = (prLoop + 1) % 26; }, 300);
    return () => { clearInterval(id); clearInterval(prTimer); };
  });
</script>

{#snippet fmSizes()}
  <NumberStepper label="width" bind:value={fmWEdit} min={240} max={1200} step={10} onchange={() => (fmW = fmWEdit)} />
  <NumberStepper label="max height" bind:value={fmHEdit} min={100} max={900} step={10} disabled={fmTall} onchange={() => (fmH = fmHEdit)} />
  <span class="pg-tag">{fmW} x {fmTall ? 'layer' : fmH} px</span>
{/snippet}

{#snippet fmShort()}
  <div class="pg-form-hint">Usage this pack saw outside of Kite. It is added to the totals.</div>
  <div class="pg-form-grid">
    <div class="pg-fld"><span class="pg-fld-label">Cycles</span><NumberStepper bind:value={fmCycles} min={0} step={0.5} decimals={1} /></div>
    <div class="pg-fld"><span class="pg-fld-label">Flight hours</span><NumberStepper bind:value={fmHours} min={0} step={0.5} decimals={1} /></div>
    <div class="pg-fld"><span class="pg-fld-label">Discharged (mAh)</span><NumberStepper bind:value={fmMah} min={0} step={100} decimals={0} /></div>
    <div class="pg-fld"><span class="pg-fld-label">Charges</span><NumberStepper bind:value={fmCharges} min={0} step={1} decimals={0} /></div>
  </div>
{/snippet}

{#snippet fmLong()}
  <div class="pg-form-grid">
    <label class="pg-fld"><span class="pg-fld-label">Name *</span><input class="pg-fld-input" type="text" bind:value={fmName} /></label>
    <label class="pg-fld"><span class="pg-fld-label">Type</span>
      <select class="pg-fld-input"><option>Airplane</option><option>Multirotor</option><option>VTOL</option><option>Rover</option></select>
    </label>
    <label class="pg-fld"><span class="pg-fld-label">Manufacturer</span><input class="pg-fld-input" type="text" /></label>
    <label class="pg-fld"><span class="pg-fld-label">Model</span><input class="pg-fld-input" type="text" /></label>
    <div class="pg-fld"><span class="pg-fld-label">Take-off weight (g)</span><NumberStepper bind:value={fmWeight} min={0} max={50000} step={50} decimals={0} /></div>
    <div class="pg-fld"><span class="pg-fld-label">Retractable gear</span><Toggle checked={fmGear} onchange={(c) => (fmGear = c)} title="Retractable gear" /></div>
    <div class="pg-fld"><span class="pg-fld-label">Battery cells</span><NumberStepper bind:value={fmCells} min={1} max={24} step={1} decimals={0} /></div>
    <div class="pg-fld"><span class="pg-fld-label">Capacity (mAh)</span><NumberStepper bind:value={fmCapacity} min={0} max={100000} step={100} decimals={0} /></div>
    <label class="pg-fld"><span class="pg-fld-label">Flight controller</span><input class="pg-fld-input" type="text" /></label>
    <label class="pg-fld"><span class="pg-fld-label">ESC</span><input class="pg-fld-input" type="text" /></label>
    <label class="pg-fld"><span class="pg-fld-label">Motor</span><input class="pg-fld-input" type="text" /></label>
    <label class="pg-fld"><span class="pg-fld-label">Propeller</span><input class="pg-fld-input" type="text" /></label>
    <label class="pg-fld"><span class="pg-fld-label">Receiver</span><input class="pg-fld-input" type="text" /></label>
    <label class="pg-fld"><span class="pg-fld-label">Video transmitter</span><input class="pg-fld-input" type="text" /></label>
    <label class="pg-fld"><span class="pg-fld-label">Camera</span><input class="pg-fld-input" type="text" /></label>
    <label class="pg-fld"><span class="pg-fld-label">GPS</span><input class="pg-fld-input" type="text" /></label>
    <label class="pg-fld"><span class="pg-fld-label">In service since</span><input class="pg-fld-input" type="date" /></label>
    <label class="pg-fld"><span class="pg-fld-label">Serial number</span><input class="pg-fld-input" type="text" /></label>
  </div>
  <label class="pg-fld pg-fld-wide"><span class="pg-fld-label">Notes</span><textarea class="pg-fld-input pg-fld-area" rows="3"></textarea></label>
{/snippet}

{#snippet cfSizes()}
  <NumberStepper label="max width" bind:value={cfMaxWEdit} min={240} max={1200} step={10} onchange={() => (cfMaxW = cfMaxWEdit)} />
  <NumberStepper label="max height" bind:value={cfMaxHEdit} min={100} max={900} step={10} onchange={() => (cfMaxH = cfMaxHEdit)} />
  <span class="pg-tag">{cfMaxW} x {cfMaxH} px</span>
{/snippet}

<!-- Floating test switcher (outside the panel so it doesn't affect the panel's width). -->
<div class="pg-switcher">
  {#each variants as v}
    <button class="pg-sw" class:active={variant === v} onclick={() => (variant = v)}>{v}</button>
  {/each}
</div>

<PanelShell {variant} title={label} detailTitle="Detail region">
  {#snippet headerActions()}
    {#if variant !== 'info'}
      <Button icon="settings" title="Settings" />
      <Button icon={wide ? 'chevronLeft' : 'chevronRight'} title="Expand / collapse" onclick={() => (wide = !wide)} />
    {/if}
  {/snippet}
  {#snippet toolbar()}
    {#if variant !== 'info'}<div class="pg-ph pg-ph-row">toolbar — title · buttons · search</div>{/if}
  {/snippet}

  {#snippet body()}
    {#if variant === 'info'}
      <div class="pg-info">
        <div class="pg-irow"><span>Status</span><span>Connected</span></div>
        <div class="pg-irow"><span>FC</span><span>INAV 8.0</span></div>
        <div class="pg-irow"><span>Board</span><span>MATEKH743</span></div>
        <div class="pg-irow"><span>Type</span><span>Airplane</span></div>
      </div>
    {:else}
      <div class="pg-note">General, 28 px</div>
      <div class="pg-gallery">
        <Button variant="standard" icon="edit">Standard</Button>
        <Button variant="mode" active>Mode A</Button>
        <Button variant="mode">Mode B</Button>
        <SegmentedToggle options={[{ value: 'rec', label: 'Recording' }, { value: 'bbx', label: 'Blackbox' }]} value={segVal} onchange={(v) => (segVal = v)} />
        <Button variant="data" icon="download">FC Download</Button>
        <Button variant="warning" icon="warning">Warning</Button>
        <Button variant="danger" icon="delete">Delete</Button>
        <Button variant="danger" icon="delete" title="Delete (list row)" />
        <Button variant="standard" disabled>Disabled</Button>
        <select class="pg-select"><option>Select</option><option>Other</option></select>
        <input class="pg-select" type="text" placeholder="Text input" />
        <NumberStepper bind:value={numVal} min={0} max={100} />
        <Toggle checked={togVal} onchange={(c) => (togVal = c)} title="Toggle" />
        <Toggle checked={true} disabled title="Toggle (disabled)" />
      </div>
      <Foldout title="Fold-out, 30 px (neighbours + 2)">
        <div class="pg-line">fold-out content</div>
      </Foldout>

      <div class="pg-note pg-gap">Flight control, 32 px (container class ctl-flight)</div>
      <div class="ctl-flight">
        <div class="pg-gallery">
          <Button variant="standard">Change Alt</Button>
          <Button variant="mode" active>Loiter</Button>
          <NumberStepper bind:value={numVal} min={0} max={100} />
          <HoldToConfirm variant="warning" onconfirm={() => {}}>Hold: RTL</HoldToConfirm>
        </div>
        <Foldout title="Fold-out, 34 px">
          <div class="pg-line">fold-out content</div>
        </Foldout>
      </div>

      <div class="pg-note pg-gap">Inline (inside a text row) and dense rows</div>
      <div class="pg-gallery">
        <span class="pg-inline">Battery <Button variant="compact" icon="edit" title="Edit (selection list or linked entry)" /> <Button variant="compact" icon="link">Link</Button> <Button variant="warning" size="inline" icon="close" title="Unlink" /> <Button variant="danger" size="inline" icon="delete">Raw File</Button></span>
        <Button variant="standard" size="sm">dense row, sm 24</Button>
      </div>
      <div class="pg-note pg-gap">Dialogs (panel/Dialog.svelte)</div>
      <div class="pg-gallery">
        <Button variant="standard" onclick={() => (dialog = 'framed')}>Dialog, framed</Button>
        <Button variant="standard" onclick={() => (dialog = 'plain')}>Dialog, framed=false</Button>
      </div>
      <div class="pg-note pg-gap">Confirmation (panel/Confirmation.svelte)</div>
      <div class="pg-gallery">
        {#each cfCases as c}
          <Button variant="standard" onclick={() => cfShow(c)}>{c.name}</Button>
        {/each}
      </div>
      <div class="pg-gallery">
        <span class="pg-inline">blocking <Toggle checked={cfBlocking} onchange={(c) => (cfBlocking = c)} title="blocking (next dialog)" /></span>
        {@render cfSizes()}
      </div>
      <div class="pg-line">Last result: {cfResult}</div>
      <div class="pg-note pg-gap">Form (panel/FormDialog.svelte)</div>
      <div class="pg-gallery">
        <Button variant="standard" onclick={() => fmShow('short')}>Short form</Button>
        <Button variant="standard" onclick={() => fmShow('long')}>Long form</Button>
      </div>
      <div class="pg-gallery">
        <span class="pg-inline">blocking <Toggle checked={fmBlocking} onchange={(c) => (fmBlocking = c)} title="blocking (next dialog)" /></span>
        <span class="pg-inline">tall <Toggle checked={fmTall} onchange={fmSetTall} title="tall: no height limit of its own" /></span>
        {@render fmSizes()}
      </div>
      <div class="pg-line">Last result: {fmResult}</div>
      <div class="pg-note pg-gap">Progress notice (panel/ProgressNotice.svelte)</div>
      <div class="pg-gallery">
        <Button variant="standard" onclick={() => prRun('bar')}>Notice with bar</Button>
        <Button variant="standard" onclick={() => prRun('wave')}>Notice with animation</Button>
      </div>
      <div class="pg-gallery">
        <span class="pg-inline">blocking <Toggle checked={prBlocking} onchange={(c) => (prBlocking = c)} title="blocking: centred, dimmed backdrop" /></span>
        <span class="pg-inline">inline <Toggle checked={prInline} onchange={(c) => (prInline = c)} title="inline: placed by the caller, e.g. below the replay player" /></span>
        <NumberStepper label="width" bind:value={prWEdit} min={200} max={700} step={10} onchange={() => (prW = prWEdit)} />
      </div>
      {#if prOpen && prInline && !prBlocking}
        <div class="pg-player-mock">replay player (mock)</div>
        <ProgressNotice
          inline
          title={prOpen === 'bar' ? 'Preparing HI-RES replay' : 'Compacting database'}
          value={prOpen === 'bar' ? (Math.min(prStep, PR_STEPS) / PR_STEPS) * 100 : null}
          counter={prOpen === 'bar' ? `${Math.min(prStep, PR_STEPS)} of ${PR_STEPS} · ~120 MB` : ''}
          width={prW}
        />
      {/if}
      <div class="pg-note pg-gap">Progress bar in a panel (panel/ProgressBar.svelte)</div>
      <ProgressBar value={Math.min(100, prLoop * 4.17)} label="Downloading mission" counter={`${Math.min(24, prLoop)} of 24`} />
      <div class="pg-pb-gap"></div>
      <ProgressBar label="Sampling terrain" />
      <div class="pg-note pg-gap">Bar only, no label and no counter</div>
      <ProgressBar value={Math.min(100, prLoop * 4.17)} />
      <div class="pg-note pg-gap">Progress bar in a frame (e.g. below Connect)</div>
      <div class="pg-pb-frame">
        <ProgressBar value={Math.min(4, Math.floor(prLoop / 6)) * 25} label="Reading configuration" counter={`${Math.min(4, Math.floor(prLoop / 6))} of 4`} />
      </div>
      <div class="pg-note pg-gap">Placeholder content</div>
      {#each Array(8) as _, i}<div class="pg-line">placeholder row {i + 1}</div>{/each}
    {/if}
  {/snippet}

  {#snippet footer()}
    {#if variant !== 'info'}
      <Button variant="standard">Cancel</Button>
      <Button variant="data" icon="upload" full>FC Upload</Button>
      <Button variant="danger" icon="delete">Delete</Button>
    {/if}
  {/snippet}

  {#snippet detailActions()}
    <span class="pg-tag">detail header</span>
  {/snippet}
  {#snippet detailToolbar()}
    <div class="pg-ph pg-ph-row">detail toolbar</div>
  {/snippet}
  {#snippet detail()}
    <div class="pg-ph pg-fill">
      <div class="pg-note">detail framed field (1:2 right column)</div>
      {#each Array(10) as _, i}<div class="pg-line">detail row {i + 1}</div>{/each}
    </div>
  {/snippet}
  {#snippet detailFooter()}
    <div class="pg-ph pg-ph-row">detail footer — buttons</div>
  {/snippet}

  {#snippet params()}
    <div class="pg-note">parameter column (fullscreen left)</div>
    {#each Array(8) as _, i}<div class="pg-line">param {i + 1}</div>{/each}
  {/snippet}
</PanelShell>

<!-- Outside the shell: its blur would be the containing block of the fixed backdrop. -->
{#if dialog}
  <Dialog title={dialog === 'framed' ? 'Dialog, framed' : 'Dialog, framed=false'} width={420} framed={dialog === 'framed'} onclose={() => (dialog = null)} closeOnBackdrop>
    {#each Array(30) as _, i}<div class="pg-line">dialog body row {i + 1}</div>{/each}
    {#snippet buttons()}
      <Button variant="standard" onclick={() => (dialog = null)}>Cancel</Button>
      <Button variant="data" icon="save" onclick={() => (dialog = null)}>Save</Button>
    {/snippet}
  </Dialog>
{/if}

{#if cfOpen}
  <Confirmation
    title={cfOpen.title}
    message={cfOpen.message}
    options={cfOpen.options}
    checkbox={cfOpen.checkbox}
    blocking={cfOpenBlocking}
    maxWidth={cfMaxW}
    maxHeight={cfMaxH}
    onresult={cfDone}
  />
  <!-- Above the dialog layer, so the sizes can be set while the dialog is open. -->
  <div class="pg-cf-sizes">{@render cfSizes()}</div>
{/if}

{#if prOpen && (prBlocking || !prInline)}
  <ProgressNotice
    title={prOpen === 'bar' ? 'Exporting flights' : 'Compacting database'}
    value={prOpen === 'bar' ? (Math.min(prStep, PR_STEPS) / PR_STEPS) * 100 : null}
    counter={prOpen === 'bar' ? `${Math.min(prStep, PR_STEPS)} of ${PR_STEPS} flights` : ''}
    blocking={prBlocking}
    width={prW}
  />
{/if}

{#if fmOpen}
  <FormDialog
    title={fmOpen === 'short' ? 'Add battery usage' : 'New vehicle'}
    options={fmOptions}
    tall={fmTall}
    blocking={fmOpenBlocking}
    width={fmW}
    maxHeight={fmH}
    onresult={fmDone}
  >
    {#if fmOpen === 'short'}{@render fmShort()}{:else}{@render fmLong()}{/if}
  </FormDialog>
  <div class="pg-cf-sizes">
    <span class="pg-inline">tall <Toggle checked={fmTall} onchange={fmSetTall} title="tall: no height limit of its own" /></span>
    {@render fmSizes()}
  </div>
{/if}

<style>
  .pg-player-mock {
    margin-top: 6px; padding: 10px; border: 1px dashed #555; border-radius: 4px;
    font-size: 11px; color: #949494; text-align: center;
  }
  .pg-pb-gap { height: 8px; }
  .pg-pb-frame {
    width: 220px; padding: 6px 8px; border: 1px solid #555; border-radius: 4px; background: rgba(0, 0, 0, 0.12);
  }

  /* Demo form fields, the look of the vehicle and battery forms. */
  .pg-form-hint { font-size: 12px; color: #bbb; margin-bottom: 8px; }
  .pg-form-grid { display: grid; grid-template-columns: 1fr 1fr; gap: 6px 10px; }
  .pg-fld { display: block; }
  .pg-fld-wide { margin-top: 6px; }
  .pg-fld-label { display: block; font-size: 11px; font-weight: 600; color: #949494; text-transform: uppercase; letter-spacing: 0.04em; margin-bottom: 3px; }
  .pg-fld-input { box-sizing: border-box; width: 100%; height: 28px; padding: 0 8px; font-size: 12px; color: #e0e0e0; background: #434343; border: 1px solid #555; border-radius: 4px; font-family: 'Segoe UI', Tahoma, sans-serif; }
  .pg-fld-input:focus { outline: none; border-color: #37a8db; }
  .pg-fld-area { height: auto; padding: 5px 8px; resize: vertical; }

  .pg-switcher {
    position: fixed;
    top: 58px;
    left: 50%;
    transform: translateX(-50%);
    z-index: 300;
    display: flex;
    gap: 3px;
    padding: 3px;
    border-radius: 6px;
    background: rgba(0, 0, 0, 0.55);
    backdrop-filter: var(--panel-blur, blur(10px));
    -webkit-backdrop-filter: var(--panel-blur, blur(10px));
  }
  .pg-sw {
    padding: 2px 7px; font-size: 10px; border: 1px solid #555; border-radius: 4px;
    background: #2a2a2a; color: #aaa; cursor: pointer; text-transform: uppercase;
  }
  .pg-sw:hover { background: rgba(55, 168, 219, 0.18); color: #e0e0e0; }
  .pg-sw.active { border-color: #37a8db; color: #37a8db; background: rgba(55, 168, 219, 0.15); }

  .pg-cf-sizes {
    position: fixed;
    top: 8px;
    left: 50%;
    transform: translateX(-50%);
    z-index: 10001;
    display: flex;
    align-items: center;
    gap: 8px;
    padding: 4px 8px;
    border-radius: 6px;
    background: rgba(0, 0, 0, 0.7);
  }

  .pg-ph {
    border: 1px dashed rgba(55, 168, 219, 0.4); border-radius: 4px;
    color: #8aa; background: rgba(55, 168, 219, 0.05);
  }
  .pg-ph-row { padding: 6px 8px; font-size: 11px; text-align: center; }
  .pg-fill { height: 100%; padding: 8px; }
  .pg-note { color: #37a8db; font-size: 11px; margin-bottom: 6px; }
  .pg-line {
    padding: 5px 8px; margin-bottom: 4px; font-size: 12px; color: #bbb;
    background: #353535; border: 1px solid #444; border-radius: 4px;
  }
  .pg-tag { font-size: 10px; color: #8aa; }
  .pg-gallery { display: flex; flex-wrap: wrap; align-items: center; gap: 6px; margin-bottom: 6px; }
  .pg-gap { margin-top: 12px; }
  .pg-inline { display: inline-flex; align-items: center; gap: 4px; font-size: 12px; color: #e0e0e0; }
  .pg-select {
    height: 28px; padding: 0 8px; font: inherit; font-size: 12px; color: #e0e0e0;
    background: #434343; border: 1px solid #555; border-radius: 4px;
  }

  /* Info: short label : value rows (no-wrap → the panel sizes to content, capped at 360). */
  .pg-info { display: flex; flex-direction: column; gap: 6px; }
  .pg-irow {
    display: flex; justify-content: space-between; gap: 24px; white-space: nowrap;
    font-size: 12px; padding: 4px 6px; border-radius: 4px; background: #353535;
  }
  .pg-irow span:first-child { color: #949494; }
</style>
