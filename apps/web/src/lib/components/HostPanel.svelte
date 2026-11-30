<script lang="ts">
  import * as Card from '#lib/components/ui/card'
  import { Button } from '#lib/components/ui/button'
  import { Input } from '#lib/components/ui/input'
  import { Label } from '#lib/components/ui/label'
  import CopyButton from './CopyButton.svelte'
  import ThroughputChart from './ThroughputChart.svelte'
  import type { Session } from '#lib/state/session.svelte'
  import type { TransportKind } from '#lib/api/schema'
  import { formatBits, formatBytes } from '#lib/format'
  import {
    defaultHostForm,
    hostSpecFromForm,
    hostTransports,
    showsPort,
    showsSignalUrl,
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

  let form = $state(defaultHostForm())

  const host = $derived(session.snapshot?.host ?? null)
  const stopReason = $derived(session.snapshot?.host_stop_reason ?? null)
  const transports = $derived(hostTransports(session.snapshot?.transports ?? []))
  const spec = $derived(hostSpecFromForm(form))
</script>

<Card.Root class="min-w-0">
  <Card.Header>
    <Card.Title>Host a test</Card.Title>
    <Card.Description>Starts a netsu server on this machine for another machine to connect to.</Card.Description>
  </Card.Header>
  <Card.Content class="grid gap-4">
    {#if !host}
      <fieldset class="grid gap-3">
        <div class="grid gap-3 sm:grid-cols-2">
          <div class="grid gap-1.5">
            <Label for="host-transport">Transport</Label>
            <select id="host-transport" class={field} bind:value={form.transport}>
              {#each transports as t (t)}
                <option value={t}>{TRANSPORT_NAMES[t]}</option>
              {/each}
            </select>
          </div>
          {#if showsPort(form.transport)}
            <div class="grid gap-1.5">
              <Label for="host-port">Port</Label>
              <Input id="host-port" inputmode="numeric" bind:value={form.port} />
            </div>
          {/if}
          {#if showsSignalUrl(form.transport)}
            <div class="grid gap-1.5 sm:col-span-2">
              <Label for="host-signal">Signal URL</Label>
              <Input id="host-signal" placeholder="Default" bind:value={form.signalUrl} />
            </div>
          {/if}
        </div>
        {#if form.transport === 'quic'}
          <p class="text-muted-foreground text-xs">Uses a self-signed certificate.</p>
        {/if}
      </fieldset>
      {#if stopReason}
        <p class="text-destructive break-words text-sm">The host stopped: {stopReason}</p>
      {/if}
      <div class="flex justify-end">
        <Button onclick={() => spec && session.startHost(spec)} disabled={!spec}>Start hosting</Button>
      </div>
    {:else}
      {@const info = host.info}
      <div class="flex items-center justify-between gap-2">
        <p class="text-sm">
          {host.phase === 'listening' ? 'Listening' : 'Starting…'}
          {#if info?.port}<span class="text-muted-foreground"> on port {info.port}</span>{/if}
        </p>
        <Button variant="destructive" onclick={() => session.stopHost()}>Stop</Button>
      </div>

      {#if info}
        <dl class="grid gap-1 text-sm">
          {#if info.addresses.length}
            <dt class="text-muted-foreground">Addresses</dt>
            <dd class="font-mono break-all">{info.addresses.join(', ')}</dd>
          {/if}
          {#if info.code}
            <dt class="text-muted-foreground">Code</dt>
            <dd class="font-mono break-all">{info.code}</dd>
          {/if}
          {#if info.ticket}
            <dt class="text-muted-foreground">Ticket</dt>
            <dd class="font-mono break-all">{info.ticket}</dd>
          {/if}
        </dl>
        <div class="grid gap-2">
          <p class="text-muted-foreground text-sm">Run this on the other machine:</p>
          <pre class="bg-muted overflow-x-auto rounded-md p-2 font-mono text-xs whitespace-pre-wrap break-all">{info.client_command}</pre>
          <div><CopyButton text={info.client_command} label="Copy command" /></div>
        </div>
      {/if}

      <ThroughputChart intervals={host.intervals} label="Incoming throughput" />
      {#if host.last_test}
        <p class="text-sm">
          Last test: <span class="tabular-nums">{formatBits(host.last_test.bits_per_second)}</span>
          over {host.last_test.duration_seconds.toFixed(1)} s ({formatBytes(host.last_test.bytes)})
        </p>
      {/if}
    {/if}
  </Card.Content>
</Card.Root>
