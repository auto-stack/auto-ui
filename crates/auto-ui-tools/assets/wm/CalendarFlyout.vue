<script setup lang="ts">
// 任务栏右下角日历与行程弹窗（Vue 桌面轨 —— 对拍原生桌面 calendar_flyout.rs）：
// Windows 11 / macOS 风格，锚定在底栏上方右侧，点击外部 scrim 或按 Esc 关闭。
// 当 016-calendar 后端代理可用时，自动读写 /apps/016-calendar/api/v1/* 真数据。
import { computed, onBeforeUnmount, onMounted, ref, watch } from 'vue'

const props = defineProps<{ open: boolean }>()
const emit = defineEmits<{ close: []; openCalendar: [] }>()

interface CalEventItem {
  id: string
  title: string
  start: string
  end: string
  all_day?: boolean
  category?: string
  location?: string
  recurrence?: string
}

interface MiniCell {
  dateStr: string
  dayNum: number
  isOtherMonth: boolean
  isToday: boolean
  isSelected: boolean
  eventCount: number
}

const WEEKDAYS_LONG = ['星期日', '星期一', '星期二', '星期三', '星期四', '星期五', '星期六']

const now = ref(new Date())
const viewYear = ref(now.value.getFullYear())
const viewMonth = ref(now.value.getMonth() + 1) // 1..12
const selectedDate = ref(fmtDate(now.value))
const weekStartSun = ref(false)
const quickTitle = ref('')
const statusErr = ref('')
const statusOk = ref('')
const loading = ref(false)
const events = ref<CalEventItem[]>([])

let clockTimer: number | null = null

function pad2(n: number): string {
  return n < 10 ? `0${n}` : String(n)
}

function fmtDate(d: Date): string {
  return `${d.getFullYear()}-${pad2(d.getMonth() + 1)}-${pad2(d.getDate())}`
}

const todayStr = computed(() => fmtDate(now.value))
const liveClock = computed(() => {
  const d = now.value
  return `${pad2(d.getHours())}:${pad2(d.getMinutes())}:${pad2(d.getSeconds())}`
})
const liveDateCn = computed(() => {
  const d = now.value
  return `${d.getFullYear()}年${d.getMonth() + 1}月${d.getDate()}日 ${WEEKDAYS_LONG[d.getDay()]}`
})
const monthTitle = computed(() => `${viewYear.value}年${viewMonth.value}月`)
const weekdayHeaders = computed(() =>
  weekStartSun.value
    ? ['日', '一', '二', '三', '四', '五', '六']
    : ['一', '二', '三', '四', '五', '六', '日'],
)

function gridBounds(): { start: Date; end: Date } {
  const first = new Date(viewYear.value, viewMonth.value - 1, 1)
  const dow = first.getDay() // 0=Sun..6=Sat
  const lead = weekStartSun.value ? dow : (dow + 6) % 7
  const start = new Date(viewYear.value, viewMonth.value - 1, 1 - lead)
  const end = new Date(start.getFullYear(), start.getMonth(), start.getDate() + 41)
  return { start, end }
}

const eventsByDate = computed<Record<string, CalEventItem[]>>(() => {
  const map: Record<string, CalEventItem[]> = {}
  for (const ev of events.value) {
    const day = (ev.start || '').slice(0, 10)
    if (day.length !== 10) continue
    if (!map[day]) map[day] = []
    map[day].push(ev)
  }
  return map
})

const cells = computed<MiniCell[]>(() => {
  const { start } = gridBounds()
  const out: MiniCell[] = []
  for (let i = 0; i < 42; i++) {
    const d = new Date(start.getFullYear(), start.getMonth(), start.getDate() + i)
    const ds = fmtDate(d)
    out.push({
      dateStr: ds,
      dayNum: d.getDate(),
      isOtherMonth: d.getFullYear() !== viewYear.value || d.getMonth() + 1 !== viewMonth.value,
      isToday: ds === todayStr.value,
      isSelected: ds === selectedDate.value,
      eventCount: (eventsByDate.value[ds] || []).length,
    })
  }
  return out
})

const selectedEvents = computed<CalEventItem[]>(() => eventsByDate.value[selectedDate.value] || [])

async function loadEvents(): Promise<void> {
  const { start, end } = gridBounds()
  const fromStr = fmtDate(start)
  const toStr = fmtDate(end)
  loading.value = true
  try {
    const res = await fetch(
      `/apps/016-calendar/api/v1/events?from_date=${encodeURIComponent(fromStr)}&to_date=${encodeURIComponent(toStr)}`,
    )
    if (res.ok) {
      const data = await res.json()
      if (data && data.ok && Array.isArray(data.events)) {
        events.value = data.events
        statusErr.value = ''
      }
    }
  } catch {
    // 后端未代理时静默保持本地态，不阻断月历导航
  } finally {
    loading.value = false
  }
}

async function quickCreate(): Promise<void> {
  const title = quickTitle.value.trim()
  if (!title) {
    statusErr.value = '请输入日程标题'
    return
  }
  const date = selectedDate.value || todayStr.value
  const payload = {
    title,
    start: `${date} 09:00`,
    end: `${date} 10:00`,
    notes: '',
    all_day: false,
    category: 'work',
    location: '',
    recurrence: '',
    recurrence_until: '',
    reminder_min: 15,
  }
  try {
    const res = await fetch('/apps/016-calendar/api/v1/events/create-rich', {
      method: 'POST',
      headers: { 'Content-Type': 'application/json' },
      body: JSON.stringify(payload),
    })
    if (res.ok) {
      const data = await res.json()
      if (data && data.ok) {
        quickTitle.value = ''
        statusErr.value = ''
        statusOk.value = `已添加到 ${date}`
        await loadEvents()
        return
      }
      statusErr.value = `创建失败 (${data?.err_code || 'error'})`
      return
    }
    statusErr.value = '请先打开「日历」应用以启用本地同步'
  } catch {
    statusErr.value = '请先打开「日历」应用以启用本地同步'
  }
}

function prevMonth(): void {
  if (viewMonth.value <= 1) {
    viewYear.value -= 1
    viewMonth.value = 12
  } else {
    viewMonth.value -= 1
  }
  statusOk.value = ''
  void loadEvents()
}

function nextMonth(): void {
  if (viewMonth.value >= 12) {
    viewYear.value += 1
    viewMonth.value = 1
  } else {
    viewMonth.value += 1
  }
  statusOk.value = ''
  void loadEvents()
}

function goToday(): void {
  const d = new Date()
  now.value = d
  viewYear.value = d.getFullYear()
  viewMonth.value = d.getMonth() + 1
  selectedDate.value = fmtDate(d)
  statusOk.value = ''
  void loadEvents()
}

function selectDay(cell: MiniCell): void {
  selectedDate.value = cell.dateStr
  statusOk.value = ''
  if (cell.isOtherMonth) {
    const parts = cell.dateStr.split('-').map(Number)
    if (parts.length === 3) {
      viewYear.value = parts[0]
      viewMonth.value = parts[1]
      void loadEvents()
    }
  }
}

function eventTimeLabel(ev: CalEventItem): string {
  if (ev.all_day) return '全天'
  const st = (ev.start || '').split(' ')[1] || ''
  const en = (ev.end || '').split(' ')[1] || ''
  if (st && en) return `${st}-${en}`
  return st || '全天'
}

function categoryColor(cat?: string): string {
  switch (cat) {
    case 'meeting':
      return '#0ea5e9'
    case 'personal':
      return '#10b981'
    case 'important':
      return '#f43f5e'
    case 'focus':
      return '#f59e0b'
    default:
      return '#6366f1'
  }
}

function categoryLabel(cat?: string): string {
  switch (cat) {
    case 'meeting':
      return '会议'
    case 'personal':
      return '个人'
    case 'important':
      return '重要'
    case 'focus':
      return '学习'
    default:
      return '工作'
  }
}

function onKey(e: KeyboardEvent): void {
  if (e.key === 'Escape' && props.open) {
    emit('close')
  }
}

watch(
  () => props.open,
  (isOpen) => {
    if (isOpen) {
      now.value = new Date()
      statusOk.value = ''
      void loadEvents()
    }
  },
  { immediate: true },
)

onMounted(() => {
  window.addEventListener('keydown', onKey)
  clockTimer = window.setInterval(() => {
    now.value = new Date()
  }, 1000)
})

onBeforeUnmount(() => {
  window.removeEventListener('keydown', onKey)
  if (clockTimer !== null) window.clearInterval(clockTimer)
})
</script>

<template>
  <div
    v-if="open"
    class="fixed inset-0 z-50"
    data-testid="calendar-flyout"
  >
    <div class="absolute inset-0" @click="emit('close')" />
    <div
      class="absolute right-3 bottom-16 w-[364px] max-w-[calc(100vw-24px)] max-h-[calc(100vh-84px)] flex flex-col gap-2.5 p-3 rounded-2xl border border-border bg-card/95 shadow-2xl backdrop-blur"
    >
      <!-- Header: live clock + full date + open full calendar -->
      <div class="flex items-center justify-between gap-2">
        <div class="min-w-0">
          <div class="text-xl font-semibold text-foreground tabular-nums leading-tight">
            {{ liveClock }}
          </div>
          <div class="text-xs text-muted-foreground mt-0.5">
            {{ liveDateCn }}
          </div>
        </div>
        <div class="flex items-center gap-1 shrink-0">
          <button
            class="h-7 px-2.5 rounded-lg text-xs font-medium bg-primary/15 text-primary hover:bg-primary/25 transition-colors"
            data-testid="calendar-flyout-open-app"
            @click="emit('openCalendar')"
          >
            打开日历
          </button>
          <button
            class="h-7 w-7 rounded-lg text-sm text-muted-foreground hover:bg-accent"
            aria-label="close calendar"
            data-testid="calendar-flyout-close"
            @click="emit('close')"
          >
            ×
          </button>
        </div>
      </div>

      <!-- Mini Calendar Grid -->
      <div class="rounded-xl border border-border bg-muted/40 p-2.5 flex flex-col gap-1.5">
        <div class="flex items-center justify-between gap-1">
          <span class="text-xs font-semibold text-foreground">{{ monthTitle }}</span>
          <div class="flex items-center gap-1">
            <button
              class="h-6 px-1.5 rounded text-[10px] text-muted-foreground hover:bg-accent"
              @click="weekStartSun = !weekStartSun"
            >
              {{ weekStartSun ? '周日起' : '周一起' }}
            </button>
            <button
              class="h-6 w-6 rounded text-xs text-foreground hover:bg-accent"
              aria-label="previous month"
              @click="prevMonth"
            >
              ‹
            </button>
            <button
              class="h-6 px-2 rounded text-[11px] font-medium bg-primary/15 text-primary hover:bg-primary/25"
              @click="goToday"
            >
              今
            </button>
            <button
              class="h-6 w-6 rounded text-xs text-foreground hover:bg-accent"
              aria-label="next month"
              @click="nextMonth"
            >
              ›
            </button>
          </div>
        </div>

        <div class="grid grid-cols-7 gap-0.5 text-center">
          <span
            v-for="wd in weekdayHeaders"
            :key="wd"
            class="text-[11px] font-medium text-muted-foreground py-0.5"
          >
            {{ wd }}
          </span>
        </div>

        <div class="grid grid-cols-7 gap-0.5">
          <button
            v-for="cell in cells"
            :key="cell.dateStr"
            class="flex flex-col items-center justify-center py-1 rounded-lg text-xs transition-colors"
            :class="
              cell.isSelected
                ? 'bg-primary text-primary-foreground font-semibold'
                : cell.isToday
                  ? 'bg-primary/15 text-primary font-semibold'
                  : cell.isOtherMonth
                    ? 'text-muted-foreground/45 hover:bg-accent/50'
                    : 'text-foreground hover:bg-accent'
            "
            @click="selectDay(cell)"
          >
            <span class="leading-none">{{ cell.dayNum }}</span>
            <span
              class="text-[9px] leading-none mt-0.5"
              :class="
                cell.eventCount > 0
                  ? cell.isSelected
                    ? 'text-primary-foreground'
                    : 'text-primary'
                  : 'text-transparent'
              "
            >
              •
            </span>
          </button>
        </div>
      </div>

      <!-- Selected Date Agenda + Quick Add -->
      <div class="rounded-xl border border-border bg-muted/40 p-2.5 flex flex-col gap-2 min-h-0 flex-1">
        <div class="flex items-center justify-between">
          <span class="text-xs font-semibold text-foreground">{{ selectedDate }} 行程</span>
          <span class="text-[11px] text-muted-foreground">
            {{ loading ? '同步中…' : `${selectedEvents.length} 条` }}
          </span>
        </div>

        <div class="flex flex-col gap-1.5 overflow-y-auto max-h-40 pr-0.5">
          <div
            v-if="selectedEvents.length === 0"
            class="text-xs text-muted-foreground text-center py-3"
          >
            当日暂无日程安排
          </div>
          <div
            v-for="ev in selectedEvents"
            :key="`${ev.id}-${ev.start}`"
            class="flex items-center gap-2 px-2 py-1.5 rounded-lg border border-border bg-card"
          >
            <span
              class="w-1 h-7 rounded-full shrink-0"
              :style="{ backgroundColor: categoryColor(ev.category) }"
            />
            <div class="min-w-0 flex-1">
              <div class="text-xs font-medium text-foreground truncate">{{ ev.title }}</div>
              <div class="text-[11px] text-muted-foreground flex items-center gap-1.5 truncate">
                <span :style="{ color: categoryColor(ev.category) }">{{ eventTimeLabel(ev) }}</span>
                <span>· {{ categoryLabel(ev.category) }}</span>
                <span v-if="ev.location" class="truncate">· {{ ev.location }}</span>
              </div>
            </div>
          </div>
        </div>

        <div
          v-if="statusErr"
          class="text-[11px] text-destructive bg-destructive/10 px-2 py-1 rounded"
        >
          {{ statusErr }}
        </div>
        <div v-else-if="statusOk" class="text-[11px] text-emerald-600 dark:text-emerald-400">
          {{ statusOk }}
        </div>

        <div class="flex items-center gap-1.5">
          <input
            v-model="quickTitle"
            class="flex-1 h-8 px-2.5 rounded-lg border border-border bg-background text-xs text-foreground outline-none focus:border-primary"
            placeholder="快速添加当日日程（回车保存）…"
            data-testid="calendar-flyout-quick-input"
            @keydown.enter="quickCreate"
          >
          <button
            class="h-8 px-2.5 rounded-lg bg-primary text-primary-foreground text-xs font-medium hover:bg-primary/90 shrink-0"
            data-testid="calendar-flyout-quick-add"
            @click="quickCreate"
          >
            + 添加
          </button>
        </div>
      </div>
    </div>
  </div>
</template>
