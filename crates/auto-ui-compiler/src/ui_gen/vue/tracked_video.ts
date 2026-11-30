type VideoBinding_INDEX = {
  source: string
  id: string
  resourceRevision: string
  revision: number
  sessionKey: string
  paused: boolean
  volume: number
  muted: boolean
  rate: number
  position: number
  seekRevision: number
}

type VideoClient_INDEX = {
  anchor: HTMLVideoElement
  binding: VideoBinding_INDEX
  publish: (payload: string) => void
}

type VideoPlayback_INDEX = {
  el: HTMLVideoElement
  binding?: VideoBinding_INDEX
  seekRevision: number
  playAttempt?: number
  error?: { code: string, message: string }
  observations: Map<VideoClient_INDEX, string>
  listeners: AbortController
}

const videoOwner_INDEX = getCurrentInstance()?.appContext
const videoSessionSymbol_INDEX = Symbol.for("auto.ui.video.sessions")
const videoRegistry_INDEX: Map<string, VideoPlayback_INDEX> = videoOwner_INDEX
  ? ((videoOwner_INDEX.provides as Record<symbol, any>)[videoSessionSymbol_INDEX] ||= new Map())
  : new Map()
let currentVideo_INDEX: VideoPlayback_INDEX | undefined
let videoClient_INDEX: VideoClient_INDEX | undefined

function sameResource_INDEX(a: VideoBinding_INDEX, b: VideoBinding_INDEX) {
  return a.source === b.source && a.id === b.id && a.resourceRevision === b.resourceRevision
}

function videoObserve_INDEX(playback: VideoPlayback_INDEX) {
  const { el, binding } = playback
  if (!binding) return
  const data: Record<string, unknown> = {
    resourceId: binding.id, resourceRevision: binding.resourceRevision, source: binding.source,
  }
  if (!binding.source) {
    data.state = "idle"
  } else if (el.error || playback.error) {
    data.state = "error"
    data.code = playback.error?.code || "media_error"
    data.message = playback.error?.message || el.error?.message || "媒体加载或解码失败"
  } else if (el.ended && !el.seeking) {
    data.state = "ended"
  } else if (el.readyState < HTMLMediaElement.HAVE_METADATA || (!el.paused && el.readyState < 3)) {
    data.state = "loading"
  } else {
    data.state = el.paused ? "paused" : "playing"
  }
  if (el.readyState >= HTMLMediaElement.HAVE_METADATA && !el.error) {
    data.volume = Math.round(el.volume * 100)
    data.muted = el.muted
    data.rate = el.playbackRate
    if (!el.seeking && Number.isFinite(el.currentTime)) data.currentTime = el.currentTime
    if (Number.isFinite(el.duration) && el.duration > 0) data.duration = el.duration
    data.seekable = Number.isFinite(el.duration) && el.duration > 0 && el.seekable.length > 0
    const decoded = (el as HTMLVideoElement & { webkitAudioDecodedByteCount?: number }).webkitAudioDecodedByteCount
    if (el.currentTime > 1 && typeof decoded === "number") data.audioTrackSupported = decoded > 0
  }
  const observation = JSON.stringify(data)
  for (const [client, previous] of playback.observations) {
    if (previous !== observation && sameResource_INDEX(client.binding, binding)) {
      playback.observations.set(client, observation)
      client.publish(observation)
    }
  }
}

function videoApply_INDEX(playback: VideoPlayback_INDEX) {
  const { el, binding } = playback
  if (!binding || !binding.source) {
    videoObserve_INDEX(playback)
    return
  }
  if (binding.volume >= 0 && binding.volume <= 100 && Number.isInteger(binding.volume)) el.volume = binding.volume / 100
  el.muted = binding.muted
  if ([0.5, 1, 1.5, 2].includes(binding.rate) && el.playbackRate !== binding.rate) {
    try {
      el.playbackRate = binding.rate
    } catch (error) {
      playback.error = { code: "rate_rejected", message: String(error) }
    }
  }
  if (Number.isSafeInteger(binding.seekRevision) && binding.seekRevision > playback.seekRevision
      && Number.isFinite(binding.position) && Number.isFinite(el.duration) && el.duration > 0 && el.seekable.length) {
    playback.seekRevision = binding.seekRevision
    try {
      el.currentTime = Math.min(el.duration, Math.max(0, binding.position))
    } catch (error) {
      playback.error = { code: "seek_rejected", message: String(error) }
    }
  }
  if (binding.paused) {
    el.pause()
    playback.playAttempt = undefined
  } else if (el.paused && playback.playAttempt !== binding.revision) {
    const attempt = binding.revision
    playback.playAttempt = attempt
    if (playback.error?.code === "play_rejected") playback.error = undefined
    void el.play().catch((error: unknown) => {
      if (playback.listeners.signal.aborted || !playback.binding
          || playback.playAttempt !== attempt || playback.binding.paused
          || !sameResource_INDEX(playback.binding, binding)) return
      playback.error = { code: "play_rejected", message: String(error) }
      videoObserve_INDEX(playback)
    })
  }
  videoObserve_INDEX(playback)
}

function makeVideoPlayback_INDEX(el: HTMLVideoElement, seekRevision: number): VideoPlayback_INDEX {
  const playback: VideoPlayback_INDEX = {
    el, seekRevision, observations: new Map(), listeners: new AbortController(),
  }
  for (const name of ["loadedmetadata", "progress", "playing", "pause", "waiting", "timeupdate",
    "seeked", "volumechange", "ratechange", "ended", "error"]) {
    el.addEventListener(name, () => {
      if (name === "loadedmetadata" || name === "progress") videoApply_INDEX(playback)
      else videoObserve_INDEX(playback)
    }, { signal: playback.listeners.signal })
  }
  return playback
}

function attachSharedVideo_INDEX(playback: VideoPlayback_INDEX, client: VideoClient_INDEX) {
  const { anchor } = client
  if (!anchor.parentNode) return
  playback.el.className = anchor.className
  playback.el.title = anchor.title
  anchor.after(playback.el)
}

function detachVideo_INDEX() {
  const playback = currentVideo_INDEX
  const client = videoClient_INDEX
  currentVideo_INDEX = undefined
  videoClient_INDEX = undefined
  if (!playback || !client) return
  playback.observations.delete(client)
  if (playback.observations.size) {
    const next = playback.observations.keys().next().value
    if (next) attachSharedVideo_INDEX(playback, next)
    return
  }
  playback.listeners.abort()
  playback.el.pause()
  playback.el.removeAttribute("src")
  playback.el.load()
  if (client.binding.sessionKey) {
    playback.el.remove()
    videoRegistry_INDEX.delete(client.binding.sessionKey)
  }
}

onBeforeUnmount(detachVideo_INDEX)
onMounted(() => {
  watchEffect(() => {
    const binding: VideoBinding_INDEX = {
      source: MEDIA_SRC,
      id: MEDIA_ID,
      resourceRevision: MEDIA_RESOURCE_REVISION,
      revision: CONTROL_REVISION,
      sessionKey: SESSION_KEY,
      paused: MEDIA_PAUSED,
      volume: MEDIA_VOLUME,
      muted: MEDIA_MUTED,
      rate: MEDIA_RATE,
      position: MEDIA_POSITION,
      seekRevision: SEEK_REVISION,
    }
    const anchor = VIDEO_REF.value
    if (!anchor) return
    let client = videoClient_INDEX
    let playback = currentVideo_INDEX
    if (!client || !playback || client.binding.sessionKey !== binding.sessionKey
        || (!binding.sessionKey && client.anchor !== anchor)) {
      const consumed = client?.binding.seekRevision || 0
      detachVideo_INDEX()
      playback = binding.sessionKey ? videoRegistry_INDEX.get(binding.sessionKey) : undefined
      if (!playback) {
        const el = binding.sessionKey ? document.createElement("video") : anchor
        el.playsInline = true
        el.preload = "auto"
        playback = makeVideoPlayback_INDEX(el, consumed)
        if (binding.sessionKey) videoRegistry_INDEX.set(binding.sessionKey, playback)
      }
      client = { anchor, binding, publish: payload => OBSERVED_HANDLER(payload) }
      playback.observations.set(client, "")
      currentVideo_INDEX = playback
      videoClient_INDEX = client
    }
    client.anchor = anchor
    client.binding = binding
    if (binding.sessionKey) attachSharedVideo_INDEX(playback, client)
    if (playback.binding && binding.revision < playback.binding.revision) return
    if (binding.sessionKey && (!playback.binding || !sameResource_INDEX(playback.binding, binding))) {
      playback.seekRevision = playback.binding?.seekRevision || 0
      playback.playAttempt = undefined
      playback.error = undefined
      if (binding.source) playback.el.src = binding.source
      else {
        playback.el.removeAttribute("src")
        playback.el.load()
      }
    }
    playback.binding = binding
    videoApply_INDEX(playback)
  }, { flush: "post" })
})
