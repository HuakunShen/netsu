<script lang="ts">
  import { chartPath } from '#lib/chart'
  import { formatBits } from '#lib/format'
  import type { Interval } from '#lib/api/schema'

  let { intervals, label }: { intervals: Interval[]; label: string } = $props()
  const width = 300
  const height = 100
  const chart = $derived(chartPath(intervals, width, height))
</script>

<figure class="grid gap-1">
  <svg
    viewBox="0 0 {width} {height}"
    preserveAspectRatio="none"
    class="bg-muted/40 h-40 w-full rounded-md"
    role="img"
    aria-label={label}
  >
    {#if chart.path}
      <path
        d={chart.path}
        fill="none"
        stroke="var(--chart-1)"
        stroke-width="2"
        vector-effect="non-scaling-stroke"
        stroke-linejoin="round"
      />
    {/if}
  </svg>
  <figcaption class="text-muted-foreground flex justify-between text-xs">
    <span>{intervals.length} intervals</span>
    <span>peak {chart.maxBitsPerSecond > 0 ? formatBits(chart.maxBitsPerSecond) : '—'}</span>
  </figcaption>
</figure>
