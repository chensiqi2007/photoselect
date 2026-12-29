<script setup lang="ts">
import { ref, onMounted, computed } from "vue";
import {
  X,
  Server,
  Wifi,
  FolderOpen,
  CheckCircle2,
  AlertCircle,
  Loader2,
  Plus,
  Trash2,
  RefreshCw,
  ShieldCheck,
} from "lucide-vue-next";
import { usePhotoStore } from "../../stores/photoStore";
import { useI18n } from "../../i18n";
import type { NetworkConnectionResult, NetworkShareInfo } from "../../types/photo";

const store = usePhotoStore();
const { t } = useI18n();

const isLight = computed(() => store.theme === "light");

const editingId = ref<string | null>(null);
const name = ref("");
const host = ref("");
const share = ref("");
const customPath = ref("");
const username = ref("");
const password = ref("");
const clearPassword = ref(false);
const hasSavedPassword = ref(false);

const subnetPrefix = ref("");
const subnetLocalIp = ref("");
const scanError = ref("");

const sharesHost = ref("");
const shares = ref<NetworkShareInfo[]>([]);
const isListingShares = ref(false);
const sharesError = ref("");

const isTesting = ref(false);
const isSaving = ref(false);
const testResult = ref<NetworkConnectionResult | null>(null);
const formError = ref("");

const loadDeviceIntoForm = () => {
  const dev = store.editingNetworkDevice;
  if (!dev) {
    editingId.value = null;
    name.value = "";
    host.value = "";
    share.value = "";
    customPath.value = "";
    username.value = "";
    password.value = "";
    clearPassword.value = false;
    hasSavedPassword.value = false;
    return;
  }
  editingId.value = dev.id;
  name.value = dev.name;
  host.value = dev.host;
  share.value = dev.share;
  customPath.value = dev.path;
  username.value = dev.username;
  password.value = "";
  clearPassword.value = false;
  hasSavedPassword.value = dev.hasPassword;
};

onMounted(async () => {
  loadDeviceIntoForm();
  try {
    const info = await store.getLocalSubnet();
    subnetLocalIp.value = info.localIp;
    subnetPrefix.value = info.prefix;
  } catch {
    subnetPrefix.value = "192.168.1";
  }
});

const handleScanLan = async () => {
  scanError.value = "";
  shares.value = [];
  sharesError.value = "";
  try {
    await store.discoverNasDevices(subnetPrefix.value);
  } catch (err) {
    scanError.value = String(err);
  }
};

const handleFillHost = (ip: string, suggestedPath: string) => {
  host.value = ip;
  if (!name.value.trim()) {
    name.value = `NAS (${ip})`;
  }
  if (!share.value.trim()) {
    customPath.value = suggestedPath;
  }
  testResult.value = null;
};

const handleListShares = async (targetHost: string) => {
  sharesHost.value = targetHost;
  sharesError.value = "";
  shares.value = [];
  isListingShares.value = true;
  try {
    shares.value = await store.listNetworkShares(targetHost);
    if (shares.value.length === 0) {
      sharesError.value = t.value.network.noPublicShares;
    }
  } catch (err) {
    sharesError.value = String(err);
  } finally {
    isListingShares.value = false;
  }
};

const handlePickShare = (item: NetworkShareInfo) => {
  host.value = sharesHost.value;
  share.value = item.name;
  customPath.value = item.path;
  if (!name.value.trim() || name.value.startsWith("NAS (")) {
    name.value = `${item.name} (${sharesHost.value})`;
  }
  testResult.value = null;
};

const handlePickSubdir = (subdir: string) => {
  const base = testResult.value?.path || customPath.value;
  if (!base) return;
  const sep = base.includes("\\") ? "\\" : "/";
  const trimmed = base.replace(/[\\/]+$/, "");
  customPath.value = `${trimmed}${sep}${subdir}`;
  if (share.value && !share.value.includes(subdir)) {
    share.value = `${share.value}${sep}${subdir}`;
  }
};

const handleTest = async () => {
  formError.value = "";
  testResult.value = null;
  isTesting.value = true;
  try {
    const res = await store.testNetworkConnection({
      deviceId: editingId.value,
      host: host.value,
      share: share.value,
      customPath: customPath.value,
      username: username.value,
      password: password.value || null,
    });
    testResult.value = res;
  } catch (err) {
    formError.value = String(err);
  } finally {
    isTesting.value = false;
  }
};

const handleSave = async (openAfterSave: boolean) => {
  formError.value = "";
  if (!host.value.trim() && !customPath.value.trim()) {
    formError.value = t.value.network.hostOrPathRequired;
    return;
  }
  isSaving.value = true;
  try {
    const saved = await store.saveNetworkDevice({
      id: editingId.value,
      name: name.value,
      host: host.value,
      share: share.value,
      customPath: customPath.value,
      username: username.value,
      password: password.value || null,
      clearPassword: clearPassword.value,
      protocol: host.value.trim() || customPath.value.trim().startsWith("\\\\") ? "smb" : "mount",
    });
    editingId.value = saved.id;
    hasSavedPassword.value = saved.hasPassword;
    password.value = "";
    clearPassword.value = false;

    if (openAfterSave) {
      const res = await store.testNetworkConnection({
        deviceId: saved.id,
        host: saved.host,
        share: saved.share,
        customPath: saved.path,
        username: saved.username,
      });
      testResult.value = res;
      if (res.ok && res.accessible) {
        store.closeNetworkModal();
        await store.loadFolder(res.path);
        store.showToast(`${t.value.network.connectedToast}: ${saved.name}`);
      } else {
        formError.value = res.message;
      }
    } else {
      store.showToast(`${t.value.network.savedToast}: ${saved.name}`);
      store.closeNetworkModal();
    }
  } catch (err) {
    formError.value = String(err);
  } finally {
    isSaving.value = false;
  }
};

const handleDelete = async () => {
  if (!editingId.value) return;
  try {
    await store.deleteNetworkDevice(editingId.value);
    store.closeNetworkModal();
  } catch (err) {
    formError.value = String(err);
  }
};
</script>

<template>
  <div
    class="fixed inset-0 z-50 flex items-center justify-center p-4 bg-black/65 backdrop-blur-md"
    @click.self="store.closeNetworkModal()"
  >
    <div
      class="w-full max-w-2xl max-h-[88vh] flex flex-col rounded-2xl border shadow-2xl overflow-hidden"
      :class="isLight ? 'bg-white border-zinc-200 text-zinc-900' : 'bg-[#1C1C1E] border-white/[0.12] text-[#F5F5F7]'"
    >
      <!-- 顶部标题栏 -->
      <div
        class="px-5 py-3.5 border-b flex items-center justify-between flex-shrink-0"
        :class="isLight ? 'border-zinc-200 bg-zinc-50' : 'border-white/[0.08] bg-[#161618]'"
      >
        <div class="flex items-center space-x-2.5">
          <div class="w-8 h-8 rounded-xl bg-[#0A84FF]/15 border border-[#0A84FF]/30 flex items-center justify-center text-[#0A84FF]">
            <Server class="w-4 h-4" />
          </div>
          <div>
            <h2 class="text-sm font-semibold">
              {{ editingId ? t.network.editTitle : t.network.addTitle }}
            </h2>
            <p class="text-[11px]" :class="isLight ? 'text-zinc-500' : 'text-[#8E8E93]'">
              {{ t.network.subtitle }}
            </p>
          </div>
        </div>
        <button
          @click="store.closeNetworkModal()"
          class="p-1.5 rounded-lg transition-colors cursor-pointer"
          :class="isLight ? 'hover:bg-zinc-200 text-zinc-500' : 'hover:bg-white/[0.08] text-[#8E8E93] hover:text-white'"
        >
          <X class="w-4 h-4" />
        </button>
      </div>

      <!-- 主内容区 -->
      <div class="flex-1 overflow-y-auto p-5 space-y-5 text-xs">
        <!-- 1. 局域网自动发现 -->
        <div
          class="p-3.5 rounded-xl border space-y-3"
          :class="isLight ? 'bg-zinc-50 border-zinc-200' : 'bg-black/25 border-white/[0.08]'"
        >
          <div class="flex items-center justify-between gap-2 flex-wrap">
            <div class="flex items-center space-x-1.5 font-semibold text-xs">
              <Wifi class="w-3.5 h-3.5 text-[#30D158]" />
              <span>{{ t.network.lanDiscovery }}</span>
              <span
                v-if="subnetLocalIp"
                class="text-[10px] font-mono font-normal px-1.5 py-0.5 rounded bg-emerald-500/10 text-emerald-400"
              >
                {{ subnetLocalIp }}
              </span>
            </div>

            <div class="flex items-center space-x-2">
              <input
                v-model="subnetPrefix"
                type="text"
                placeholder="192.168.1"
                class="w-28 px-2 py-1 rounded-lg border text-[11px] font-mono focus:outline-none focus:border-[#0A84FF]"
                :class="isLight ? 'bg-white border-zinc-300 text-zinc-900' : 'bg-[#1C1C1E] border-white/[0.1] text-white'"
              />
              <span class="text-[10px] font-mono opacity-60">.1–254</span>
              <button
                @click="handleScanLan"
                :disabled="store.isDiscoveringNas"
                class="inline-flex items-center space-x-1 px-3 py-1 rounded-lg bg-[#30D158]/20 hover:bg-[#30D158]/30 text-[#30D158] border border-[#30D158]/35 text-[11px] font-medium cursor-pointer disabled:opacity-50"
              >
                <Loader2 v-if="store.isDiscoveringNas" class="w-3 h-3 animate-spin" />
                <RefreshCw v-else class="w-3 h-3" />
                <span>{{ store.isDiscoveringNas ? t.network.scanning : t.network.scanLan }}</span>
              </button>
            </div>
          </div>

          <p v-if="scanError" class="text-[11px] text-rose-400">{{ scanError }}</p>

          <div v-if="store.discoveredNas.length > 0" class="space-y-1.5 max-h-36 overflow-y-auto">
            <div
              v-for="item in store.discoveredNas"
              :key="item.ip"
              class="flex items-center justify-between gap-2 px-3 py-2 rounded-lg border"
              :class="isLight ? 'bg-white border-zinc-200' : 'bg-[#1C1C1E] border-white/[0.06]'"
            >
              <div class="flex items-center space-x-2 min-w-0">
                <Server class="w-3.5 h-3.5 text-[#0A84FF] shrink-0" />
                <span class="font-mono font-semibold">{{ item.ip }}</span>
                <span class="text-[10px] font-mono opacity-60">{{ item.latencyMs }}ms</span>
              </div>
              <div class="flex items-center space-x-1.5 shrink-0">
                <button
                  @click="handleListShares(item.ip)"
                  class="px-2 py-0.5 rounded bg-white/[0.08] hover:bg-white/[0.14] text-[10px] cursor-pointer"
                  :class="isLight ? '!bg-zinc-100 hover:!bg-zinc-200 text-zinc-700' : 'text-[#D1D1D6]'"
                >
                  {{ t.network.listShares }}
                </button>
                <button
                  @click="handleFillHost(item.ip, item.suggestedPath)"
                  class="px-2 py-0.5 rounded bg-[#0A84FF]/20 hover:bg-[#0A84FF]/30 text-[#0A84FF] border border-[#0A84FF]/30 text-[10px] font-medium cursor-pointer"
                >
                  {{ t.network.useDevice }}
                </button>
              </div>
            </div>
          </div>
          <p v-else-if="!store.isDiscoveringNas" class="text-[10px] opacity-60">
            {{ t.network.scanHint }}
          </p>

          <!-- 共享目录列表 -->
          <div v-if="isListingShares || shares.length > 0 || sharesError" class="pt-2 border-t border-white/[0.06] space-y-1.5">
            <div v-if="isListingShares" class="flex items-center space-x-1.5 text-[11px] opacity-75">
              <Loader2 class="w-3 h-3 animate-spin" />
              <span>{{ t.network.loadingShares }} {{ sharesHost }}...</span>
            </div>
            <div v-if="shares.length > 0" class="flex flex-wrap gap-1.5">
              <button
                v-for="sh in shares"
                :key="sh.name"
                @click="handlePickShare(sh)"
                class="inline-flex items-center space-x-1 px-2.5 py-1 rounded-lg bg-[#0A84FF]/15 hover:bg-[#0A84FF]/25 text-[#64D2FF] border border-[#0A84FF]/30 text-[11px] font-mono cursor-pointer"
                :title="sh.comment || sh.path"
              >
                <FolderOpen class="w-3 h-3" />
                <span>{{ sh.name }}</span>
              </button>
            </div>
            <p v-if="sharesError" class="text-[10px] text-amber-400">{{ sharesError }}</p>
          </div>
        </div>

        <!-- 2. 手动连接表单 -->
        <div class="grid grid-cols-1 sm:grid-cols-2 gap-3">
          <label class="space-y-1">
            <span class="text-[11px] opacity-75">{{ t.network.deviceName }}</span>
            <input
              v-model="name"
              type="text"
              :placeholder="t.network.deviceNamePlaceholder"
              class="w-full px-3 py-1.5 rounded-lg border text-xs focus:outline-none focus:border-[#0A84FF]"
              :class="isLight ? 'bg-white border-zinc-300 text-zinc-900' : 'bg-black/30 border-white/[0.1] text-white placeholder-[#636366]'"
            />
          </label>

          <label class="space-y-1">
            <span class="text-[11px] opacity-75">{{ t.network.host }}</span>
            <input
              v-model="host"
              type="text"
              placeholder="192.168.1.10"
              class="w-full px-3 py-1.5 rounded-lg border text-xs font-mono focus:outline-none focus:border-[#0A84FF]"
              :class="isLight ? 'bg-white border-zinc-300 text-zinc-900' : 'bg-black/30 border-white/[0.1] text-white placeholder-[#636366]'"
            />
          </label>

          <label class="space-y-1">
            <span class="text-[11px] opacity-75">{{ t.network.shareName }}</span>
            <input
              v-model="share"
              type="text"
              placeholder="Photos"
              class="w-full px-3 py-1.5 rounded-lg border text-xs font-mono focus:outline-none focus:border-[#0A84FF]"
              :class="isLight ? 'bg-white border-zinc-300 text-zinc-900' : 'bg-black/30 border-white/[0.1] text-white placeholder-[#636366]'"
            />
          </label>

          <label class="space-y-1">
            <span class="text-[11px] opacity-75">{{ t.network.customPath }}</span>
            <input
              v-model="customPath"
              type="text"
              placeholder="\\192.168.1.10\Photos 或 /mnt/nas/photos"
              class="w-full px-3 py-1.5 rounded-lg border text-xs font-mono focus:outline-none focus:border-[#0A84FF]"
              :class="isLight ? 'bg-white border-zinc-300 text-zinc-900' : 'bg-black/30 border-white/[0.1] text-white placeholder-[#636366]'"
            />
          </label>

          <label class="space-y-1">
            <span class="text-[11px] opacity-75">{{ t.network.username }}</span>
            <input
              v-model="username"
              type="text"
              :placeholder="t.network.optional"
              class="w-full px-3 py-1.5 rounded-lg border text-xs focus:outline-none focus:border-[#0A84FF]"
              :class="isLight ? 'bg-white border-zinc-300 text-zinc-900' : 'bg-black/30 border-white/[0.1] text-white placeholder-[#636366]'"
            />
          </label>

          <label class="space-y-1">
            <span class="text-[11px] opacity-75 flex items-center space-x-1">
              <span>{{ t.network.password }}</span>
              <ShieldCheck v-if="hasSavedPassword" class="w-3 h-3 text-[#30D158]" :title="t.network.passwordSavedHint" />
            </span>
            <input
              v-model="password"
              type="password"
              :placeholder="hasSavedPassword ? t.network.passwordSavedPlaceholder : t.network.optional"
              class="w-full px-3 py-1.5 rounded-lg border text-xs focus:outline-none focus:border-[#0A84FF]"
              :class="isLight ? 'bg-white border-zinc-300 text-zinc-900' : 'bg-black/30 border-white/[0.1] text-white placeholder-[#636366]'"
            />
          </label>
        </div>

        <label v-if="hasSavedPassword" class="inline-flex items-center space-x-1.5 text-[11px] opacity-80 cursor-pointer">
          <input v-model="clearPassword" type="checkbox" class="rounded accent-rose-500" />
          <span>{{ t.network.clearSavedPassword }}</span>
        </label>

        <!-- 连通性测试结果 & 子目录快捷进入 -->
        <div
          v-if="testResult"
          class="p-3 rounded-xl border space-y-2"
          :class="testResult.ok
            ? 'bg-emerald-500/10 border-emerald-500/30 text-emerald-300'
            : 'bg-amber-500/10 border-amber-500/30 text-amber-300'"
        >
          <div class="flex items-start space-x-2">
            <CheckCircle2 v-if="testResult.ok" class="w-4 h-4 shrink-0 mt-0.5 text-emerald-400" />
            <AlertCircle v-else class="w-4 h-4 shrink-0 mt-0.5 text-amber-400" />
            <div class="min-w-0">
              <div class="font-medium text-xs">{{ testResult.message }}</div>
              <div v-if="testResult.path" class="font-mono text-[10px] opacity-80 truncate">{{ testResult.path }}</div>
            </div>
          </div>
          <div v-if="testResult.sampleEntries && testResult.sampleEntries.length > 0" class="space-y-1">
            <div class="text-[10px] opacity-80">{{ t.network.detectedSubdirs }}</div>
            <div class="flex flex-wrap gap-1.5">
              <button
                v-for="sub in testResult.sampleEntries.slice(0, 12)"
                :key="sub"
                @click="handlePickSubdir(sub)"
                class="px-2 py-0.5 rounded bg-black/25 hover:bg-black/40 border border-white/10 font-mono text-[10px] text-white cursor-pointer"
              >
                {{ sub }}
              </button>
            </div>
          </div>
        </div>

        <p v-if="formError" class="text-[11px] text-rose-400">{{ formError }}</p>
      </div>

      <!-- 底部操作栏 -->
      <div
        class="px-5 py-3 border-t flex items-center justify-between gap-2 flex-shrink-0"
        :class="isLight ? 'border-zinc-200 bg-zinc-50' : 'border-white/[0.08] bg-[#161618]'"
      >
        <div>
          <button
            v-if="editingId"
            @click="handleDelete"
            class="inline-flex items-center space-x-1 px-3 py-1.5 rounded-lg bg-rose-500/15 hover:bg-rose-500/25 text-rose-400 border border-rose-500/30 text-xs cursor-pointer"
          >
            <Trash2 class="w-3.5 h-3.5" />
            <span>{{ t.network.delete }}</span>
          </button>
        </div>

        <div class="flex items-center space-x-2">
          <button
            @click="handleTest"
            :disabled="isTesting"
            class="inline-flex items-center space-x-1 px-3 py-1.5 rounded-lg border text-xs cursor-pointer disabled:opacity-50"
            :class="isLight ? 'bg-white border-zinc-300 hover:bg-zinc-100 text-zinc-800' : 'bg-white/[0.06] border-white/[0.1] hover:bg-white/[0.12] text-[#E5E5EA]'"
          >
            <Loader2 v-if="isTesting" class="w-3.5 h-3.5 animate-spin" />
            <span>{{ t.network.testConnection }}</span>
          </button>
          <button
            @click="handleSave(false)"
            :disabled="isSaving"
            class="px-3.5 py-1.5 rounded-lg border text-xs font-medium cursor-pointer disabled:opacity-50"
            :class="isLight ? 'bg-zinc-100 border-zinc-300 hover:bg-zinc-200 text-zinc-900' : 'bg-white/[0.08] border-white/[0.12] hover:bg-white/[0.14] text-white'"
          >
            {{ t.network.save }}
          </button>
          <button
            @click="handleSave(true)"
            :disabled="isSaving"
            class="inline-flex items-center space-x-1 px-4 py-1.5 rounded-lg bg-[#0A84FF] hover:bg-[#0077ED] text-white text-xs font-semibold shadow-sm cursor-pointer disabled:opacity-50"
          >
            <Plus class="w-3.5 h-3.5" />
            <span>{{ t.network.saveAndOpen }}</span>
          </button>
        </div>
      </div>
    </div>
  </div>
</template>
