<script lang="ts">
  import { onMount } from 'svelte'
  import { Badge } from '#lib/components/ui/badge'
  import { Button } from '#lib/components/ui/button'
  import * as Card from '#lib/components/ui/card'
  import HistoryTable from '#lib/components/HistoryTable.svelte'
  import HostPanel from '#lib/components/HostPanel.svelte'
  import RunPanel from '#lib/components/RunPanel.svelte'
  import TokenGate from '#lib/components/TokenGate.svelte'
  import { createClient } from '#lib/api/client'
  import { clearToken, saveToken, takeToken } from '#lib/state/token'
  import { createSession, type Session } from '#lib/state/session.svelte'

  // The page talks only to the HTTP API. `session` is the one live connection;
  // a new token replaces it.
  let session = $state<Session | null>(null)
  let rejected = $state(false)

  const STATUS_LABEL = {
    loading: 'Connecting…',
    open: 'Live',
    reconnecting: 'Reconnecting…',
    unauthorized: 'Signed out',
  } as const

  function connect(token: string) {
    session?.destroy()
    session = createSession(createClient({ token }))
  }

  function submit(token: string) {
    saveToken(window.sessionStorage, token)
    rejected = false
    connect(token)
  }

  onMount(() => {
    const token = takeToken(window.location, window.history, window.sessionStorage)
    if (token) connect(token)
    return () => session?.destroy()
  })

  // A 401 from a token that was once accepted: forget it and ask again.
  $effect(() => {
    if (session?.status === 'unauthorized') {
      rejected = true
      clearToken(window.sessionStorage)
    }
  })
</script>

<svelte:head>
  <title>netsu</title>
</svelte:head>

<div class="mx-auto grid min-w-0 max-w-5xl gap-4 px-4 py-6">
  <header class="flex flex-wrap items-center justify-between gap-2">
    <div class="flex items-baseline gap-2">
      <h1 class="text-xl font-semibold">netsu</h1>
      {#if session?.snapshot}
        <span class="text-muted-foreground text-sm">{session.snapshot.version}</span>
      {/if}
    </div>
    {#if session && session.status !== 'unauthorized'}
      <Badge variant={session.status === 'open' ? 'secondary' : 'outline'} aria-live="polite">
        {STATUS_LABEL[session.status]}
      </Badge>
    {/if}
  </header>

  {#if session && session.lastError}
    <div class="border-destructive/40 bg-destructive/10 text-destructive flex items-start justify-between gap-3 rounded-lg border px-3 py-2 text-sm" role="alert">
      <p class="break-words">{session.lastError}</p>
      <Button variant="ghost" size="sm" onclick={() => session?.dismissError()}>Dismiss</Button>
    </div>
  {/if}

  {#if !session || session.status === 'unauthorized'}
    <TokenGate onSubmit={submit} {rejected} />
  {:else}
    <div class="grid min-w-0 gap-4 min-[900px]:grid-cols-2">
      <RunPanel {session} />
      <HostPanel {session} />
    </div>
    <Card.Root class="min-w-0">
      <Card.Header>
        <Card.Title>History</Card.Title>
      </Card.Header>
      <Card.Content>
        <HistoryTable history={session.snapshot?.history ?? []} />
      </Card.Content>
    </Card.Root>
  {/if}
</div>
