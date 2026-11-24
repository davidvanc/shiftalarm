//! De brug met het Kotlin-deel van de Android-app (`android/app/src/main/java`).
//!
//! Kotlin roept `Native.*` op: de volgende wekker uitrekenen (ook als de app dicht is),
//! een getypte naam, de terugknop en de randen van het scherm doorgeven. Rust roept
//! methodes van `MainActivity` op: wekkers zetten, de app delen, om een naam vragen.

use std::ffi::c_void;
use std::path::Path;
use std::sync::atomic::{AtomicBool, Ordering};
use std::sync::{Mutex, OnceLock};

use jni::objects::{JObject, JString, JValue};
use jni::sys::{jint, jlong, jstring};
use jni::{JNIEnv, JavaVM};
use winit::event_loop::EventLoopProxy;
use winit::platform::android::activity::AndroidApp;

use crate::{Platform, Polled};

static WAKER: OnceLock<Mutex<EventLoopProxy<()>>> = OnceLock::new();
static NAME: Mutex<Option<String>> = Mutex::new(None);
static SOUND: Mutex<Option<(String, String)>> = Mutex::new(None);
static INSETS: Mutex<Option<(f32, f32)>> = Mutex::new(None);
static BACK: AtomicBool = AtomicBool::new(false);

pub fn set_waker(proxy: EventLoopProxy<()>) {
    let _ = WAKER.set(Mutex::new(proxy));
}

/// Maakt de lus van de app wakker, zodat ze `poll` doet.
fn wake() {
    if let Some(waker) = WAKER.get() {
        if let Ok(proxy) = waker.lock() {
            let _ = proxy.send_event(());
        }
    }
}

pub struct Android {
    vm: *mut c_void,
    activity: *mut c_void,
}

impl Android {
    pub fn new(app: &AndroidApp) -> Self {
        Android { vm: app.vm_as_ptr(), activity: app.activity_as_ptr() }
    }

    /// Doet iets met MainActivity. Lukt het niet, dan komt `fallback` terug.
    fn with_activity<T>(&self, fallback: T, work: impl FnOnce(&mut JNIEnv, &JObject) -> jni::errors::Result<T>) -> T {
        // De pointers komen van android-activity en blijven geldig zolang de app leeft.
        let Ok(vm) = (unsafe { JavaVM::from_raw(self.vm.cast()) }) else {
            return fallback;
        };
        let Ok(mut env) = vm.attach_current_thread() else {
            return fallback;
        };
        let activity = unsafe { JObject::from_raw(self.activity.cast()) };
        match work(&mut env, &activity) {
            Ok(value) => value,
            Err(_) => {
                if env.exception_check().unwrap_or(false) {
                    let _ = env.exception_describe();
                    let _ = env.exception_clear();
                }
                fallback
            }
        }
    }

    /// Roept een methode van MainActivity op, zonder of met één tekst erbij.
    fn call(&self, method: &str, signature: &str, text: Option<&str>) {
        self.with_activity((), |env, activity| {
            match text {
                Some(text) => {
                    let text = JObject::from(env.new_string(text)?);
                    env.call_method(activity, method, signature, &[JValue::Object(&text)])?
                }
                None => env.call_method(activity, method, signature, &[])?,
            };
            Ok(())
        });
    }
}

impl Platform for Android {
    fn rings_itself(&self) -> bool {
        false
    }

    /// Alleen de eigen versie deelt; de Play Store-versie zegt nee.
    fn can_share(&self) -> bool {
        self.with_activity(false, |env, activity| env.call_method(activity, "canShare", "()Z", &[])?.z())
    }

    /// De Belgische feestdagen: in de eigen versie wel, in de Play Store-versie niet.
    fn holidays(&self) -> bool {
        self.with_activity(false, |env, activity| env.call_method(activity, "holidays", "()Z", &[])?.z())
    }

    /// "nl" in de eigen versie, "en" in de Play Store-versie.
    fn language(&self) -> crate::lang::Lang {
        self.with_activity(crate::lang::Lang::Nl, |env, activity| {
            let code = env.call_method(activity, "language", "()Ljava/lang/String;", &[])?.l()?;
            let code: String = env.get_string(&JString::from(code))?.into();
            Ok(crate::lang::from_code(&code))
        })
    }

    fn can_pick_sound(&self) -> bool {
        true
    }

    fn alarms_changed(&self) {
        self.call("onAlarmsChanged", "()V", None);
    }

    fn share(&self) {
        self.call("shareApp", "()V", None);
    }

    fn pick_sound(&self) {
        self.call("pickSound", "()V", None);
    }

    fn preview(&self, uri: &str) {
        self.call("previewSound", "(Ljava/lang/String;)V", Some(uri));
    }

    fn ask_name(&self, current: &str) {
        self.call("askName", "(Ljava/lang/String;)V", Some(current));
    }

    fn go_home(&self) {
        self.call("goHome", "()V", None);
    }

    fn poll(&self) -> Polled {
        Polled {
            name: NAME.lock().ok().and_then(|mut name| name.take()),
            sound: SOUND.lock().ok().and_then(|mut sound| sound.take()),
            insets: INSETS.lock().ok().and_then(|mut insets| insets.take()),
            back: BACK.swap(false, Ordering::SeqCst),
        }
    }
}

/// `Native.nextRing(pad, na)`: zie `crate::next_ring_line`.
#[no_mangle]
pub extern "system" fn Java_be_dhaeyer_shiftalarm_Native_nextRing<'local>(
    mut env: JNIEnv<'local>,
    _this: JObject<'local>,
    path: JString<'local>,
    after: jlong,
) -> jstring {
    let Ok(path) = env.get_string(&path).map(String::from) else {
        return std::ptr::null_mut();
    };
    let line = crate::next_ring_line(Path::new(&path), after);
    env.new_string(line).map(JString::into_raw).unwrap_or(std::ptr::null_mut())
}

/// `Native.nameEntered(naam)`: getypt in het venster van het toetsenbord.
#[no_mangle]
pub extern "system" fn Java_be_dhaeyer_shiftalarm_Native_nameEntered<'local>(
    mut env: JNIEnv<'local>,
    _this: JObject<'local>,
    name: JString<'local>,
) {
    if let Ok(name) = env.get_string(&name).map(String::from) {
        if let Ok(mut slot) = NAME.lock() {
            *slot = Some(name);
        }
        wake();
    }
}

/// `Native.soundPicked(adres, naam)`: een geluidsbestand gekozen in de bestandskiezer.
#[no_mangle]
pub extern "system" fn Java_be_dhaeyer_shiftalarm_Native_soundPicked<'local>(
    mut env: JNIEnv<'local>,
    _this: JObject<'local>,
    uri: JString<'local>,
    name: JString<'local>,
) {
    let uri = env.get_string(&uri).map(String::from);
    let name = env.get_string(&name).map(String::from);
    if let (Ok(uri), Ok(name)) = (uri, name) {
        if let Ok(mut slot) = SOUND.lock() {
            *slot = Some((uri, name));
        }
        wake();
    }
}

/// `Native.insetsChanged(boven, onder)`: statusbalk en navigatie, in pixels.
#[no_mangle]
pub extern "system" fn Java_be_dhaeyer_shiftalarm_Native_insetsChanged<'local>(
    _env: JNIEnv<'local>,
    _this: JObject<'local>,
    top: jint,
    bottom: jint,
) {
    if let Ok(mut slot) = INSETS.lock() {
        *slot = Some((top as f32, bottom as f32));
    }
    wake();
}

/// `Native.back()`: de terugknop of het terugveeggebaar.
#[no_mangle]
pub extern "system" fn Java_be_dhaeyer_shiftalarm_Native_back<'local>(_env: JNIEnv<'local>, _this: JObject<'local>) {
    BACK.store(true, Ordering::SeqCst);
    wake();
}
