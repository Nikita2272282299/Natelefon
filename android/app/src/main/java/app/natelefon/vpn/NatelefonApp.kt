package app.natelefon.vpn

import android.app.Application
import app.natelefon.vpn.data.AppRepository
import kotlinx.coroutines.CoroutineScope
import kotlinx.coroutines.Dispatchers
import kotlinx.coroutines.SupervisorJob
import kotlinx.coroutines.launch

class NatelefonApp : Application() {
    val repository: AppRepository by lazy { AppRepository.get(this) }
    private val appScope = CoroutineScope(SupervisorJob() + Dispatchers.IO)

    override fun onCreate() {
        super.onCreate()
        appScope.launch {
            repository.hydrate()
        }
    }
}
