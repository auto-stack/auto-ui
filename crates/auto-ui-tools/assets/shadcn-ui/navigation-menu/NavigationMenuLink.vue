<script setup lang="ts">
import type { NavigationMenuLinkEmits, NavigationMenuLinkProps } from "reka-ui"
import { getCurrentInstance } from "vue"
import {
  NavigationMenuLink,
  useForwardPropsEmits,
} from "reka-ui"

const props = defineProps<NavigationMenuLinkProps>()
const emits = defineEmits<NavigationMenuLinkEmits>()

const forwarded = useForwardPropsEmits(props, emits)
interface FragmentRouter {
  options: { history: { base: string } }
  currentRoute: { value: { path: string, query: Record<string, unknown>, hash: string } }
  push(target: { path: string, query: Record<string, unknown>, hash: string }): Promise<unknown>
}

const router = getCurrentInstance()?.appContext.config.globalProperties.$router as FragmentRouter | undefined

async function followFragment(event: MouseEvent) {
  const anchor = event.currentTarget
  if (!router?.options.history.base.includes("#") || !(anchor instanceof HTMLAnchorElement)
    || event.defaultPrevented || event.button !== 0 || event.altKey || event.ctrlKey
    || event.metaKey || event.shiftKey || (anchor.target && anchor.target !== "_self")
    || anchor.hasAttribute("download")) {
    return
  }
  const fragment = anchor.getAttribute("href")
  if (!fragment?.startsWith("#")) return

  // A bare hash would replace the route when Vue Router owns the URL hash.
  event.preventDefault()
  const { path, query } = router.currentRoute.value
  await router.push({ path, query, hash: fragment })
  if (router.currentRoute.value.path === path && router.currentRoute.value.hash === fragment) {
    const id = fragment.slice(1)
    let decodedId = id
    try { decodedId = decodeURIComponent(id) } catch { /* allow literal IDs containing % */ }
    document.getElementById(decodedId)?.scrollIntoView()
  }
}
</script>

<template>
  <NavigationMenuLink v-bind="forwarded" @click="followFragment">
    <slot />
  </NavigationMenuLink>
</template>
