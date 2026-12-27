import type { TurboModule } from 'react-native';
import { TurboModuleRegistry } from 'react-native';

export interface Spec extends TurboModule {
  open(value: Object): Promise<string | null>;
}

export default TurboModuleRegistry.getEnforcing<Spec>('NotesScreen');
