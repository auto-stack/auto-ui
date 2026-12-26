<script setup lang="ts">
// Plan 465 T6: taskbar DOM 叶 — 底栏 chrome：召唤 launcher 按钮 + 窗列
// （聚焦/关闭）+ 布局切换。结构 1:1 镜像 463 assets/shell.at 的 DesktopShell
// （对拍表见 docs/plans/reports/465-t1-host-blueprint.md §5）。
// iced 对应实现 = shell.at 经 DesktopBus 注入 __wm_wins/__wm_meta；vue 宿主
// 同进程直读 WmStore（无字符串总线，T1 蓝图登记差异）。
import { computed, onBeforeUnmount, onMounted, ref } from 'vue'
import { wm, close, focus, setLayout, cycleFocus, type LayoutModeName } from './store'
import { findApp } from '../apps-registry'

const emit = defineEmits<{ summon: []; settings: []; dashboard: []; calendar: [] }>()

// PLAN-024：dashboard 面板开合（vm 轨 dock Dashboard 钮对拍面）——
// 打开态高亮判据由宿主 `dashboardOpen` prop 直读（__wm_dashboard 同型）。
const props = defineProps<{ dashboardOpen?: boolean; calendarOpen?: boolean }>()

const WEEKDAYS_SHORT = ['周日', '周一', '周二', '周三', '周四', '周五', '周六']
const now = ref(new Date())
let clockTimer: number | null = null

const clockText = computed(() => {
  const d = now.value
  const hh = d.getHours() < 10 ? `0${d.getHours()}` : String(d.getHours())
  const mm = d.getMinutes() < 10 ? `0${d.getMinutes()}` : String(d.getMinutes())
  return `${hh}:${mm}`
})

const dateText = computed(() => {
  const d = now.value
  return `${d.getMonth() + 1}月${d.getDate()}日 ${WEEKDAYS_SHORT[d.getDay()]}`
})

onMounted(() => {
  clockTimer = window.setInterval(() => {
    now.value = new Date()
  }, 1000)
})

onBeforeUnmount(() => {
  if (clockTimer !== null) window.clearInterval(clockTimer)
})

// Plan 559 W4: ⚙️ settings entry — vue-track parity of the vm shell's gear
// (551 T2 semantics: opens the os-config window). Presence-gated on the
// generated registry: solo checkouts without the os-config sibling render
// no gear instead of a dead button.
const settingsApp = findApp('os-config')

const sorted = computed(() => [...wm.wins].sort((a, b) => b.z - a.z))

const layouts: { mode: LayoutModeName; icon: string; label: string }[] = [
  { mode: 'free', icon: '⊞', label: 'free' },
  { mode: 'grid', icon: '▦', label: 'grid' },
  { mode: 'master-stack', icon: '≣', label: 'master-stack' },
]

function onAltTab(): void {
  cycleFocus()
}

defineExpose({ onAltTab })
</script>

<template>
  <!-- Plan 503：stella 风刷新——56px 底栏、rounded-xl 按钮格、激活窗
       accent-light 底 + 2px 竖条、hover accent-light（无 scale/无描边）。 -->
  <footer class="h-14 w-full flex items-center gap-2 px-2 bg-card border-t shrink-0">
    <button
      class="h-10 w-10 px-0 text-sm rounded-xl hover:bg-primary/10"
      title="Summon launcher (Ctrl+Space)"
      @click="emit('summon')"
    >
      ⊞
    </button>
    <!-- PLAN-024 v1.8：Dashboard 钮（vm shell.at widgets-gallery 字形对拍
         面；二态高亮 = dashboardOpen）。 -->
    <button
      class="h-9 w-10 px-0 text-sm rounded-xl"
      :class="props.dashboardOpen ? 'text-primary bg-primary/15' : 'hover:bg-primary/10'"
      title="Toggle dashboard"
      aria-label="toggle dashboard"
      data-testid="taskbar-dashboard"
      @click="emit('dashboard')"
    >
      ▦
    </button>
    <template v-for="w in sorted" :key="w.wid">
      <span v-if="w.focused" class="w-0.5 h-5 rounded-full bg-primary" />
      <button
        class="h-9 px-3 text-xs rounded-xl max-w-48 truncate"
        :class="w.focused ? 'bg-primary/15 text-primary' : 'hover:bg-primary/10'"
        :title="w.title"
        @click="focus(w.wid)"
      >
        {{ w.title }}
      </button>
      <button
        class="h-8 w-7 px-0 text-xs text-muted-foreground rounded-xl hover:bg-primary/10"
        :aria-label="`close ${w.title}`"
        @click="close(w.wid)"
      >
        ×
      </button>
    </template>
    <button
      v-if="settingsApp"
      class="h-9 w-10 px-0 text-sm rounded-xl hover:bg-primary/10"
      :title="`settings: ${settingsApp.title}`"
      aria-label="open settings"
      @click="emit('settings')"
    >
      ⚙️
    </button>
    <span class="flex-1" />
    <button
      v-for="l in layouts"
      :key="l.mode"
      class="h-8 w-9 px-0 text-xs rounded-xl hover:bg-primary/10"
      :class="wm.layoutMode === l.mode ? 'text-primary bg-primary/15' : ''"
      :title="`layout: ${l.label}`"
      @click="setLayout(l.mode)"
    >
      {{ l.icon }}
    </button>
    <button
      class="h-8 w-9 px-0 text-xs rounded-xl hover:bg-primary/10"
      title="cycle focus (Alt+Tab)"
      @click="onAltTab"
    >
      ⇄
    </button>
    <!-- 任务栏右下角时钟/日期入口（Windows 11 惯例）：点击弹出日历与行程面板 -->
    <button
      class="h-10 px-2.5 flex flex-col items-center justify-center rounded-xl transition-colors shrink-0"
      :class="props.calendarOpen ? 'bg-primary/15 text-primary' : 'hover:bg-primary/10 text-foreground'"
      title="日历与行程"
      aria-label="toggle calendar"
      data-testid="taskbar-clock"
      @click="emit('calendar')"
    >
      <span class="text-xs font-medium tabular-nums leading-tight">{{ clockText }}</span>
      <span class="text-[10px] text-muted-foreground leading-tight">{{ dateText }}</span>
    </button>
  </footer>
</template>
