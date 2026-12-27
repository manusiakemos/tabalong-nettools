import { createRouter, createWebHashHistory, type RouteRecordRaw } from 'vue-router'
import HomeView from './views/HomeView.vue'
import { isDesktop } from './lib/platform'
import { toolAvailable } from './lib/tools'

declare module 'vue-router' {
  interface RouteMeta {
    /** i18n key for the screen title */
    title: string
    /** where the mobile back button goes when there is no history */
    parent?: string
  }
}

const routes: RouteRecordRaw[] = [
  { path: '/', name: 'home', component: HomeView, meta: { title: 'app.name' } },
  { path: '/ping', name: 'ping', component: () => import('./views/PingView.vue'), meta: { title: 'tools.ping.name', parent: '/' } },
  {
    path: '/traceroute',
    name: 'traceroute',
    component: () => import('./views/TracerouteView.vue'),
    meta: { title: 'tools.traceroute.name', parent: '/' },
  },
  { path: '/dns', name: 'dns', component: () => import('./views/DnsView.vue'), meta: { title: 'tools.dns.name', parent: '/' } },
  {
    path: '/portscan',
    name: 'portscan',
    component: () => import('./views/PortscanView.vue'),
    meta: { title: 'tools.portscan.name', parent: '/' },
  },
  { path: '/whois', name: 'whois', component: () => import('./views/WhoisView.vue'), meta: { title: 'tools.whois.name', parent: '/' } },
  { path: '/ipinfo', name: 'ipinfo', component: () => import('./views/IpinfoView.vue'), meta: { title: 'tools.ipinfo.name', parent: '/' } },
  { path: '/telnet', name: 'telnet', component: () => import('./views/TelnetView.vue'), meta: { title: 'tools.telnet.name', parent: '/' } },
  { path: '/ssh', name: 'ssh', component: () => import('./views/SshView.vue'), meta: { title: 'tools.ssh.name', parent: '/' } },
  {
    path: '/lanscan',
    name: 'lanscan',
    component: () => import('./views/LanscanView.vue'),
    meta: { title: 'tools.lanscan.name', parent: '/' },
  },
  { path: '/subnet', name: 'subnet', component: () => import('./views/SubnetView.vue'), meta: { title: 'tools.subnet.name', parent: '/' } },
  {
    path: '/wifi',
    name: 'wifi',
    component: () => import('./views/WifiView.vue'),
    meta: { title: 'tools.wifi.name', parent: '/' },
    // macOS, Windows and Android only.
    beforeEnter: () => (toolAvailable('wifi') ? true : { path: '/' }),
  },
  {
    path: '/httpbench',
    name: 'httpbench',
    component: () => import('./views/HttpbenchView.vue'),
    meta: { title: 'tools.httpbench.name', parent: '/' },
    // Desktop only: on mobile the tool is not listed and the route goes home.
    beforeEnter: () => (isDesktop() ? true : { path: '/' }),
  },
  {
    path: '/speedtest',
    name: 'speedtest',
    component: () => import('./views/SpeedtestView.vue'),
    meta: { title: 'tools.speedtest.name', parent: '/' },
  },
  { path: '/servers', name: 'servers', component: () => import('./views/ServersView.vue'), meta: { title: 'nav.servers', parent: '/' } },
  { path: '/ai', name: 'ai', component: () => import('./views/AiView.vue'), meta: { title: 'nav.ai', parent: '/' } },
  { path: '/tasks', name: 'tasks', component: () => import('./views/TasksView.vue'), meta: { title: 'nav.tasks', parent: '/' } },
  {
    path: '/tasks/:id',
    name: 'task',
    component: () => import('./views/TaskDetailView.vue'),
    meta: { title: 'tasks.detail', parent: '/tasks' },
  },
  {
    path: '/settings',
    name: 'settings',
    component: () => import('./views/SettingsView.vue'),
    meta: { title: 'nav.settings', parent: '/' },
  },
  { path: '/:pathMatch(.*)*', redirect: '/' },
]

export const router = createRouter({
  history: createWebHashHistory(),
  routes,
})
