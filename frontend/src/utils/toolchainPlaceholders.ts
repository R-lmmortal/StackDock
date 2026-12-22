import type { ToolchainKind } from '../api';

export interface ToolchainPlaceholders {
  home: string;
  name: string;
  version: string;
}

export function toolchainPlaceholders(kind: ToolchainKind, mac: boolean): ToolchainPlaceholders {
  switch (kind) {
    case 'jdk':
      return {
        home: mac
          ? '/Library/Java/JavaVirtualMachines/temurin-21.jdk/Contents/Home'
          : 'C:\\Users\\dev\\.jdks\\temurin-21.0.5',
        name: 'JDK 21 (Temurin)',
        version: '21.0.5',
      };
    case 'maven':
      return {
        home: mac ? '/Users/dev/.sdkman/candidates/maven/3.9.9' : 'C:\\Maven\\apache-maven-3.9.9',
        name: 'Maven 3.9.9',
        version: '3.9.9',
      };
    case 'gradle':
      return {
        home: mac ? '/Users/dev/.sdkman/candidates/gradle/8.12' : 'C:\\Gradle\\gradle-8.12',
        name: 'Gradle 8.12',
        version: '8.12',
      };
    case 'node':
      return {
        home: mac ? '~/.nvm/versions/node/v22.11.0' : 'C:\\Program Files\\nodejs',
        name: 'Node.js v22.11.0',
        version: '22.11.0',
      };
    case 'python':
      return {
        home: mac
          ? '/Library/Frameworks/Python.framework/Versions/3.12'
          : 'C:\\Users\\dev\\AppData\\Local\\Programs\\Python\\Python312',
        name: 'Python 3.12.7',
        version: '3.12.7',
      };
    case 'adb':
      return {
        home: mac
          ? '/Users/dev/Library/Android/sdk/platform-tools'
          : 'C:\\Users\\dev\\AppData\\Local\\Android\\Sdk\\platform-tools',
        name: 'Android Debug Bridge',
        version: '36.0.0',
      };
    case 'go':
      return {
        home: mac ? '/usr/local/go' : 'C:\\Program Files\\Go',
        name: 'Go 1.24.1',
        version: '1.24.1',
      };
  }
}
