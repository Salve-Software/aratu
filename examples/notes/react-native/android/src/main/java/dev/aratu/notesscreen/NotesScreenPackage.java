package dev.aratu.notesscreen;

import com.facebook.react.BaseReactPackage;
import com.facebook.react.bridge.NativeModule;
import com.facebook.react.bridge.ReactApplicationContext;
import com.facebook.react.module.model.ReactModuleInfo;
import com.facebook.react.module.model.ReactModuleInfoProvider;

import java.util.Map;

/** What React Native finds of this library by itself. */
public final class NotesScreenPackage extends BaseReactPackage {
    @Override
    public NativeModule getModule(String name, ReactApplicationContext context) {
        return name.equals(NotesScreenModule.NAME) ? new NotesScreenModule(context) : null;
    }

    @Override
    public ReactModuleInfoProvider getReactModuleInfoProvider() {
        ReactModuleInfo module = new ReactModuleInfo(NotesScreenModule.NAME, NotesScreenModule.class.getName(),
                false, false, false, true);
        return () -> Map.of(NotesScreenModule.NAME, module);
    }
}
