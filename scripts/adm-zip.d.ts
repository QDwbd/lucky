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
