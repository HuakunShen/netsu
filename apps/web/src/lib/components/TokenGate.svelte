<script lang="ts">
  import * as Card from '#lib/components/ui/card'
  import { Button } from '#lib/components/ui/button'
  import { Input } from '#lib/components/ui/input'
  import { Label } from '#lib/components/ui/label'

  let { onSubmit, rejected = false }: { onSubmit: (token: string) => void; rejected?: boolean } =
    $props()
  let token = $state('')

  function submit(event: SubmitEvent) {
    event.preventDefault()
    const next = token.trim()
    if (next) onSubmit(next)
  }
</script>

<Card.Root class="mx-auto w-full max-w-md">
  <Card.Header>
    <Card.Title>Enter the access token</Card.Title>
    <Card.Description>
      Copy the token from the line `netsu web` printed, or the `?token=` link it gave you.
    </Card.Description>
  </Card.Header>
  <Card.Content>
    <form class="grid gap-3" onsubmit={submit}>
      <div class="grid gap-1.5">
        <Label for="token">Token</Label>
        <Input
          id="token"
          name="token"
          autocomplete="off"
          spellcheck="false"
          bind:value={token}
          aria-invalid={rejected}
        />
      </div>
      {#if rejected}
        <p class="text-destructive text-sm">That token was refused. Check it and try again.</p>
      {/if}
      <Button type="submit" disabled={token.trim() === ''}>Connect</Button>
    </form>
  </Card.Content>
</Card.Root>
