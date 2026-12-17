// Minimal types for adm-zip (it ships none and @types/adm-zip is
// not installed), covering only what scripts/check.ts uses.
declare module "adm-zip" {
  interface AdmZipEntry {
    entryName: string;
  }
  class AdmZip {
    constructor(filePath: string);
    getEntries(): AdmZipEntry[];
    extractAllTo(targetPath: string, overwrite?: boolean): void;
  }
  export default AdmZip;
}
