package com.github.shadowsocks.bg

/**
 * Exact JNI binding matching upstream tun2proxy-android-libs (`libtun2proxy.so`).
 * See tun2proxy/src/android.rs:
 *   Java_com_github_shadowsocks_bg_Tun2proxy_run(env, class, cli_args: jstring, tun_mtu: jchar) -> jint
 *   Java_com_github_shadowsocks_bg_Tun2proxy_stop(env, class) -> jint
 */
object Tun2proxy {
    @Volatile
    private var loaded = false

    @Synchronized
    fun ensureLoaded(): Boolean {
        if (loaded) return true
        return try {
            System.loadLibrary("tun2proxy")
            loaded = true
            true
        } catch (t: Throwable) {
            false
        }
    }

    external fun run(cliArgs: String, tunMtu: Char): Int

    external fun stop(): Int
}
