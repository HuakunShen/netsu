<script lang="ts">
  import * as Table from '#lib/components/ui/table'
  import { Badge } from '#lib/components/ui/badge'
  import type { RunRecord } from '#lib/api/schema'
  import { formatBits } from '#lib/format'

  let { history }: { history: RunRecord[] } = $props()

  function rate(record: RunRecord): string {
    const { outcome, spec } = record
    if (outcome.type !== 'finished') return '—'
    const { send_bits_per_second, receive_bits_per_second } = outcome.summary
    return formatBits(spec.reverse ? receive_bits_per_second : send_bits_per_second)
  }
</script>

{#if history.length === 0}
  <p class="text-muted-foreground text-sm">No tests yet.</p>
{:else}
  <div class="overflow-x-auto">
    <Table.Root>
      <Table.Header>
        <Table.Row>
          <Table.Head>Time</Table.Head>
          <Table.Head>Transport</Table.Head>
          <Table.Head>Target</Table.Head>
          <Table.Head>Direction</Table.Head>
          <Table.Head class="text-right">Rate</Table.Head>
          <Table.Head>Outcome</Table.Head>
        </Table.Row>
      </Table.Header>
      <Table.Body>
        {#each history as record (record.id)}
          <Table.Row>
            <Table.Cell class="whitespace-nowrap">
              {new Date(record.started_at_ms).toLocaleTimeString()}
            </Table.Cell>
            <Table.Cell>{record.spec.transport}</Table.Cell>
            <Table.Cell class="max-w-48 truncate font-mono text-xs">{record.spec.target}</Table.Cell>
            <Table.Cell>{record.spec.reverse ? 'Download' : 'Upload'}</Table.Cell>
            <Table.Cell class="text-right tabular-nums">{rate(record)}</Table.Cell>
            <Table.Cell>
              {#if record.outcome.type === 'finished'}
                <Badge variant="secondary">Finished</Badge>
              {:else if record.outcome.kind === 'cancelled'}
                <Badge variant="outline">Cancelled</Badge>
              {:else}
                <span class="text-destructive break-words text-sm">{record.outcome.message}</span>
              {/if}
            </Table.Cell>
          </Table.Row>
        {/each}
      </Table.Body>
    </Table.Root>
  </div>
{/if}
