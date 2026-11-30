<script lang="ts">
  import * as Card from '#lib/components/ui/card'
  import { Button } from '#lib/components/ui/button'
  import { Input } from '#lib/components/ui/input'
  import { Label } from '#lib/components/ui/label'
  import { Switch } from '#lib/components/ui/switch'
  import ThroughputChart from './ThroughputChart.svelte'
  import type { Session } from '#lib/state/session.svelte'
  import type { RunRecord, TransportKind } from '#lib/api/schema'
  import { formatBits, formatBytes } from '#lib/format'
  import {
    defaultRunForm,
    runSpecFromForm,
    showsBandwidth,
    showsPort,
    showsSignalUrl,
    targetLabel,
  } from '#lib/form'

  let { session }: { session: Session } = $props()

  const TRANSPORT_NAMES: Record<TransportKind, string> = {
    tcp: 'TCP',
    udp: 'UDP',
    ws: 'WebSocket',
    quic: 'QUIC',
    iroh: 'iroh',
    webrtc: 'WebRTC',
  }
  const field =
    'border-input bg-background focus-visible:ring-ring/50 h-8 w-full rounded-lg border px-2.5 text-sm outline-none focus-visible:ring-3'

  let form = $state(defaultRunForm())

  const transports = $derived(session.snapshot?.transports ?? [])
  const run = $derived(session.snapshot?.run ?? null)
  const latest = $derived(run?.intervals.at(-1) ?? null)
  const newest = $derived(session.snapshot?.history[0] ?? null)
  // Show the outcome only for the run this page started or watched.
  const shown = $derived<RunRecord | null>(
    newest && session.watchedRunId === newest.id ? newest : null,
  )
  const spec = $derived(runSpecFromForm(form))
  const headline = $derived(
    run ? (latest ? formatBits(latest.bits_per_second) : 'Connecting…') : null,
  )

  function start() {
    if (spec) void session.startRun(spec)
  }
</script>

<Card.Root class="min-w-0">
  <Card.Header>
    <Card.Title>Run a test</Card.Title>
    <Card.Description>Runs from this netsu process against another netsu or iperf3 server.</Card.Description>
  </Card.Header>
  <Card.Content>
    <fieldset disabled={run !== null} class="grid gap-3">
      <div class="grid gap-3 sm:grid-cols-2">
        <div class="grid gap-1.5">
          <Label for="run-transport">Transport</Label>
          <select id="run-transport" class={field} bind:value={form.transport}>
            {#each transports as t (t)}
              <option value={t}>{TRANSPORT_NAMES[t]}</option>
            {/each}
          </select>
        </div>
        <div class="grid gap-1.5">
          <Label for="run-target">{targetLabel(form.transport)}</Label>
          <Input id="run-target" autocomplete="off" spellcheck="false" bind:value={form.target} />
        </div>
        {#if showsPort(form.transport)}
          <div class="grid gap-1.5">
            <Label for="run-port">Port</Label>
            <Input id="run-port" inputmode="numeric" bind:value={form.port} />
          </div>
        {/if}
        <div class="grid gap-1.5">
          <Label for="run-duration">Duration (s)</Label>
          <Input id="run-duration" inputmode="numeric" bind:value={form.duration} />
        </div>
        <div class="grid gap-1.5">
          <Label for="run-parallel">Parallel streams</Label>
          <Input id="run-parallel" inputmode="numeric" bind:value={form.parallel} />
        </div>
        {#if showsBandwidth(form.transport)}
          <div class="grid gap-1.5">
            <Label for="run-bandwidth">Bandwidth</Label>
            <Input id="run-bandwidth" placeholder="5M" bind:value={form.bandwidth} />
          </div>
        {/if}
        {#if showsSignalUrl(form.transport)}
          <div class="grid gap-1.5 sm:col-span-2">
            <Label for="run-signal">Signal URL</Label>
            <Input id="run-signal" placeholder="Default" bind:value={form.signalUrl} />
          </div>
        {/if}
      </div>
      <div class="flex items-center gap-2">
        <Switch id="run-reverse" bind:checked={form.reverse} />
        <Label for="run-reverse">Reverse (the server sends)</Label>
      </div>
      {#if form.transport === 'quic'}
        <p class="text-muted-foreground text-xs">Server certificate is not verified.</p>
      {/if}
    </fieldset>

    <div class="mt-4 grid gap-3">
      {#if run}
        <div class="flex items-center justify-between gap-2">
          <p class="text-3xl font-semibold tabular-nums" aria-live="polite">{headline}</p>
          <Button variant="destructive" onclick={() => session.cancelRun(run.id)}>Cancel</Button>
        </div>
        <ThroughputChart intervals={run.intervals} label="Live throughput of this test" />
      {:else}
        <div class="flex justify-end">
          <Button onclick={start} disabled={!spec}>Start</Button>
        </div>
      {/if}

      {#if shown && !run}
        {@const outcome = shown.outcome}
        <div class="border-t pt-3 text-sm" aria-live="polite">
          {#if outcome.type === 'finished'}
            {@const s = outcome.summary}
            <dl class="grid grid-cols-2 gap-x-4 gap-y-1">
              <dt class="text-muted-foreground">Send</dt>
              <dd class="tabular-nums">{formatBits(s.send_bits_per_second)}</dd>
              <dt class="text-muted-foreground">Receive</dt>
              <dd class="tabular-nums">{formatBits(s.receive_bits_per_second)}</dd>
              <dt class="text-muted-foreground">Sent</dt>
              <dd class="tabular-nums">{formatBytes(s.sent_bytes)}</dd>
              <dt class="text-muted-foreground">Received</dt>
              <dd class="tabular-nums">{formatBytes(s.received_bytes)}</dd>
              {#if s.udp}
                <dt class="text-muted-foreground">UDP jitter</dt>
                <dd class="tabular-nums">{s.udp.jitter_ms.toFixed(2)} ms</dd>
                <dt class="text-muted-foreground">UDP loss</dt>
                <dd class="tabular-nums">{s.udp.lost_percent.toFixed(2)}% ({s.udp.lost} of {s.udp.packets})</dd>
              {/if}
            </dl>
            {#if s.connection}
              <pre class="bg-muted mt-2 overflow-x-auto rounded-md p-2 text-xs">{JSON.stringify(s.connection, null, 2)}</pre>
            {/if}
          {:else if outcome.kind === 'cancelled'}
            <p class="text-muted-foreground">Cancelled.</p>
          {:else}
            <p class="text-destructive break-words">{outcome.message}</p>
          {/if}
        </div>
      {/if}
    </div>
  </Card.Content>
</Card.Root>
